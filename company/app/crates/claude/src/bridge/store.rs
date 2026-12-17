//! Taken over from bridge/helper as it was. What the helper keeps on this computer: its secret, the number of this computer, and the videos it has a permit for.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// How many finished clips we remember, so that making one again stays the same video while it is being made again
const COUNTED_KEPT: usize = 20;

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
    /// Finished and confirmed by the bridge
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
            Some(Stage::Made) => {
                let counted = self
                    .jobs
                    .iter()
                    .filter(|j| j.stage == Stage::Counted)
                    .count();
                if counted >= COUNTED_KEPT
                    && let Some(oldest) = self.jobs.iter().position(|j| j.stage == Stage::Counted)
                {
                    self.jobs.remove(oldest);
                }
                self.set(id, Stage::Counted)
            }
            Some(Stage::Failed) => self.remove(id),
            _ => Ok(()),
        }
    }
}
