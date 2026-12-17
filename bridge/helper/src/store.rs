//! What the helper keeps on this computer: its secret, the number of this computer, and the videos it has a permit for.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

#[derive(Clone, Serialize, Deserialize)]
pub struct Secrets {
    pub person: String,
    pub helper_secret: String,
    /// Kept so the person can copy it again. The bridge itself only has a hash.
    pub link: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    /// Asked for a permit, or being made
    Open,
    /// Finished, and the bridge has not confirmed it yet
    Made,
    /// Not finished, and the bridge has not confirmed it yet
    Failed,
    /// Finished and confirmed. The clip keeps its place, so changing or renaming it is the same video.
    #[serde(alias = "Paid")]
    Counted,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub folder: String,
    pub clip: String,
    /// Seconds since 1970
    pub began: u64,
    pub stage: Stage,
}

/// Names of the clips that have a permit, by project folder
pub type Known = std::collections::HashMap<String, Vec<String>>;

pub struct Store {
    home: PathBuf,
    jobs: Vec<Job>,
}

fn random() -> String {
    format!("{:032x}", rand::random::<u128>())
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs())
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match std::fs::read(path) {
        Ok(bytes) => {
            Ok(Some(serde_json::from_slice(&bytes).with_context(|| {
                format!("{} is damaged", path.display())
            })?))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("could not read {}", path.display())),
    }
}

/// Write to a second file first, so a crash never leaves half a file.
fn write<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let draft = path.with_extension("new");
    std::fs::write(&draft, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(draft, path).with_context(|| format!("could not write {}", path.display()))
}

pub fn secrets(home: &Path) -> Result<Option<Secrets>> {
    read(&home.join("secret.json"))
}

pub fn save_secrets(home: &Path, secrets: &Secrets) -> Result<()> {
    std::fs::create_dir_all(home)?;
    write(&home.join("secret.json"), secrets)
}

/// Stays the same after a restart, so the bridge knows it is not a second computer.
/// In its own file, because a secret.json copied to another computer must count as another one.
pub fn computer_id(home: &Path) -> Result<String> {
    let path = home.join("computer.json");
    if let Some(id) = read(&path)? {
        return Ok(id);
    }
    let id = random();
    write(&path, &id)?;
    Ok(id)
}

impl Store {
    pub fn open(home: &Path) -> Result<Store> {
        Ok(Store {
            home: home.into(),
            jobs: read(&home.join("jobs.json"))?.unwrap_or_default(),
        })
    }

    fn save(&self) -> Result<()> {
        write(&self.home.join("jobs.json"), &self.jobs)
    }

    pub fn jobs(&self) -> &[Job] {
        &self.jobs
    }

    /// Written down before the permit is asked for, so a crash cannot lose a video.
    pub fn add(&mut self, folder: &str, clips: &[String]) -> Result<Vec<Job>> {
        let new: Vec<Job> = clips
            .iter()
            .map(|clip| Job {
                id: random(),
                folder: folder.into(),
                clip: clip.clone(),
                began: now(),
                stage: Stage::Open,
            })
            .collect();
        self.jobs.extend(new.iter().cloned());
        self.save()?;
        Ok(new)
    }

    pub fn set(&mut self, id: &str, stage: Stage) -> Result<()> {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.stage = stage;
        }
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        self.jobs.retain(|j| j.id != id);
        self.save()
    }

    /// The bridge has heard how this job ended.
    pub fn settled(&mut self, id: &str) -> Result<()> {
        match self.jobs.iter().find(|j| j.id == id).map(|j| j.stage) {
            Some(Stage::Made) => self.set(id, Stage::Counted),
            Some(Stage::Failed) => self.remove(id),
            _ => Ok(()),
        }
    }

    /// What one job is now. Its clip may have been renamed since it began.
    pub fn job(&self, id: &str) -> Option<Job> {
        self.jobs.iter().find(|j| j.id == id).cloned()
    }

    /// A finished clip got a new name. The place stays with the clip, or changing it again would look like a second video.
    pub fn rename(&mut self, folder: &str, from: &str, to: &str) -> Result<()> {
        for job in self
            .jobs
            .iter_mut()
            .filter(|j| j.folder == folder && j.clip == from && j.stage != Stage::Failed)
        {
            job.clip = to.into();
        }
        self.save()
    }

    /// A counted clip that is gone from its project does not need to be remembered. One that is still there always is.
    pub fn forget_gone(&mut self, folder: &str, clips: &[String]) -> Result<()> {
        let before = self.jobs.len();
        self.jobs.retain(|j| {
            !(j.stage == Stage::Counted && j.folder == folder && !clips.contains(&j.clip))
        });
        if self.jobs.len() < before {
            self.save()
        } else {
            Ok(())
        }
    }

    pub fn known(&self) -> Known {
        let mut known = Known::new();
        for j in self.jobs.iter().filter(|j| j.stage != Stage::Failed) {
            known
                .entry(j.folder.clone())
                .or_default()
                .push(j.clip.clone());
        }
        known
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paid_clips_are_remembered_as_long_as_they_exist() {
        let home = std::env::temp_dir().join(format!("edbridge/store-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&home).unwrap();
        let mut store = Store::open(&home).unwrap();
        let names: Vec<String> = (0..30).map(|i| format!("clip {i}")).collect();
        for job in store.add("folder", &names).unwrap() {
            store.set(&job.id, Stage::Made).unwrap();
            store.settled(&job.id).unwrap();
        }
        assert_eq!(store.known()["folder"].len(), 30);
        // Only when the clip is gone from the project is its place forgotten.
        store.rename("folder", "clip 0", "first").unwrap();
        store
            .forget_gone(
                "folder",
                &names[..29]
                    .iter()
                    .cloned()
                    .chain(["first".to_string()])
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        let known = &store.known()["folder"];
        assert_eq!(known.len(), 29);
        assert!(known.contains(&"first".to_string()) && !known.contains(&"clip 29".to_string()));
    }
}
