//! Taking things away. PRODUCT_DECISIONS.md: "The person can delete anything they see". Whatever is
//! chosen (clips, items, a caption, a whole lane, the captions band, raw footage) becomes the commands
//! of one edit, so Delete, the toolbar button and the right-click menus do exactly the same, as one
//! undo step. `plan` is pure and tested without a page; the rest only joins it to the page.

use editor_core::captions::Caption;
use editor_core::{
    CaptionEdit, CaptionStyle, ClipId, Command, ItemId, LaneKind, Media, Timeline, WordKey,
};
use editor_ui_kit::{Entry, Menus};
use editor_ui_state::{Selection, Whole, editor};
use leptos::prelude::*;

/// What one press of Delete does.
#[derive(Clone, Debug, PartialEq)]
pub struct Removal {
    pub commands: Vec<Command>,
}

/// The caption on screen that starts with this word of this clip. Captions are worked out again with
/// every change, so a chosen caption is found again by where it starts and not by its position.
pub fn find_caption(captions: &[Caption], clip: ClipId, first: WordKey) -> Option<&Caption> {
    captions
        .iter()
        .find(|c| c.clip == clip && c.words.first().is_some_and(|w| w.key == first))
}

/// Turn the captions off for this edit. They come back from the Text tab, or by undo.
pub fn captions_off(t: &Timeline) -> Command {
    Command::ChangeTimeline {
        timeline: t.id,
        to: editor_core::TimelineChange {
            captions: Some(CaptionStyle {
                on: false,
                ..t.captions.clone()
            }),
            ..Default::default()
        },
    }
}

/// Hide one caption. Sending this twice would show it again, so it is only made for a caption that is
/// on screen right now.
pub fn hide_caption(captions: &[Caption], clip: ClipId, first: WordKey) -> Option<Command> {
    let caption = find_caption(captions, clip, first)?;
    Some(Command::EditCaption {
        clip,
        edit: CaptionEdit::Hide {
            first: caption.words.first()?.key,
            last: caption.words.last()?.key,
        },
    })
}

/// Write the words of a caption differently. Only the text changes: the footage, the clip and the
/// times stay, and the new words share the time of the old ones. None when the text is the same or
/// empty (to take a caption away, delete it). It is the spelling of those words in the file, so it
/// shows wherever they are used.
pub fn fix_words(media: &Media, caption: &Caption, text: &str) -> Option<Command> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text == caption.text() {
        return None;
    }
    let (mut first, mut last) = (caption.words.first()?.key, caption.words.last()?.key);
    // An earlier fix over these words is taken over whole, so no old words are left behind.
    for fix in &media.word_fixes {
        if fix.first <= first && first <= fix.last {
            first = fix.first;
        }
        if fix.first <= last && last <= fix.last {
            last = fix.last;
        }
    }
    Some(Command::FixWords {
        media: media.id,
        first,
        last,
        text: Some(text),
    })
}

/// Everything on a lane, as one command. None for Main, which is never emptied by its name, and for a
/// lane with nothing on it.
pub fn clear_lane(t: &Timeline, lane: LaneKind) -> Option<Command> {
    match lane {
        LaneKind::Main => None,
        LaneKind::Captions => t.captions.on.then(|| captions_off(t)),
        other => {
            let items: Vec<ItemId> = t
                .items
                .iter()
                .filter(|i| i.lane == other)
                .map(|i| i.id)
                .collect();
            (!items.is_empty()).then_some(Command::RemoveItems { items })
        }
    }
}

/// What deleting the chosen things does, all in one step. None when nothing chosen can go.
pub fn plan(s: &Selection, t: &Timeline, captions: &[Caption], leave_gap: bool) -> Option<Removal> {
    // A highlighted stretch is the whole job: every lane loses that time and the gap closes.
    if let Some((from, to)) = s.highlight() {
        return Some(Removal {
            commands: vec![Command::DeleteRange {
                timeline: t.id,
                from,
                to,
                why: String::new(),
            }],
        });
    }
    let mut commands = Vec::new();
    if !s.clips.is_empty() {
        commands.push(Command::Delete {
            clips: s.clips.clone(),
            leave_gap,
            why: String::new(),
        });
    }
    let mut items = s.items.clone();
    let mut captions_gone = false;
    match s.whole {
        Some(Whole::Lane(LaneKind::Captions)) => captions_gone = t.captions.on,
        Some(Whole::Lane(lane)) => {
            if let Some(Command::RemoveItems { items: all }) = clear_lane(t, lane) {
                for id in all {
                    if !items.contains(&id) {
                        items.push(id);
                    }
                }
            }
        }
        _ => {}
    }
    if !items.is_empty() {
        commands.push(Command::RemoveItems { items });
    }
    if captions_gone {
        commands.push(captions_off(t));
    } else if let Some((clip, first, _)) = s.caption
        // Nothing to hide in a clip that goes, and nothing when the captions are off.
        && !s.clips.contains(&clip)
        && t.captions.on
        && let Some(hide) = hide_caption(captions, clip, first)
    {
        commands.push(hide);
    }
    // Raw footage leaves the timeline; the person's file is not touched.
    if let Some((media, span)) = s.raw {
        commands.push(Command::RemoveRaw {
            timeline: t.id,
            media,
            span,
        });
    } else if let Some(Whole::Raw(index)) = s.whole
        && let Some(part) = t.raw.get(index)
        && !part.is_used_up()
    {
        commands.push(Command::RemoveRaw {
            timeline: t.id,
            media: part.media,
            span: part.span,
        });
    }
    (!commands.is_empty()).then_some(Removal { commands })
}

/// Whether Delete has anything to do now: for the toolbar button.
pub fn can_delete() -> bool {
    let e = editor();
    let t = e.timeline.get();
    let captions = e.captions.get();
    e.selection
        .with(|s| plan(s, &t, &captions, false).is_some())
}

/// "Remove all captions", "Remove all text" and so on, for a lane's menu and its button.
pub fn remove_all_label(lane: LaneKind) -> &'static str {
    match lane {
        LaneKind::Captions => "Remove all captions",
        LaneKind::Text => "Remove all titles",
        LaneKind::Overlay => "Remove all overlays",
        LaneKind::Effects => "Remove all effects",
        LaneKind::Main => "Remove all",
        LaneKind::Music => "Remove all music",
        LaneKind::SoundEffects => "Remove all sound effects",
    }
}

// ---- Joined to the page ----

/// "Remove all captions" and its kin: one step, then nothing is chosen.
pub fn remove_all(lane: LaneKind) {
    let e = editor();
    if let Some(command) = clear_lane(&e.timeline.get_untracked(), lane) {
        e.edit(remove_all_label(lane), vec![command]);
        e.selection.set(Selection::default());
    }
}

/// Delete just the caption that is chosen, or the one at the playhead's clip and word.
pub fn delete_caption(clip: ClipId, first: WordKey) {
    let e = editor();
    if let Some(command) = hide_caption(&e.captions.get_untracked(), clip, first) {
        e.edit("Delete caption", vec![command]);
        e.selection.set(Selection::default());
    }
}

/// The name of a lane was clicked: everything on it is chosen. Main only says what to do, because
/// emptying the whole reel needs a real selection of clips (click them, or Ctrl+A).
pub fn choose_lane(lane: LaneKind) {
    let e = editor();
    if lane == LaneKind::Main {
        e.tell(
            "Click clips to choose them, or press Ctrl+A to choose all, then Delete.",
            false,
        );
        return;
    }
    e.choose(Selection {
        whole: Some(Whole::Lane(lane)),
        ..Selection::default()
    });
}

/// Right-click on a lane's name.
pub fn lane_menu(lane: LaneKind, ev: &web_sys::MouseEvent, menus: Menus) {
    let e = editor();
    let entries = if lane == LaneKind::Main {
        vec![Entry::Say(
            "Choose clips on the timeline to delete them. Ctrl+A chooses all.".into(),
        )]
    } else {
        choose_lane(lane);
        let empty = clear_lane(&e.timeline.get_untracked(), lane).is_none();
        vec![Entry::item(remove_all_label(lane), move || remove_all(lane)).disabled_if(empty)]
    };
    menus.open_for(ev, entries);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{self, Hit, Row, Scene};
    use editor_core::apply::By;
    use editor_core::library::{Library, Speech, Word};
    use editor_core::*;
    use editor_ui_state::{Marks, View};

    const T: TimelineId = TimelineId(1);

    fn seconds(s: f64) -> Ticks {
        Ticks::from_seconds(s)
    }

    fn span(a: f64, b: f64) -> library::Span {
        library::Span {
            from: seconds(a),
            to: seconds(b),
        }
    }

    /// Ten words, one every half second, with a long pause after the fifth: two captions.
    fn speech() -> Speech {
        let words = (0..10)
            .map(|i| {
                let start = i as f64 * 0.5 + if i >= 5 { 1.0 } else { 0.0 };
                Word {
                    start: seconds(start),
                    end: seconds(start + 0.4),
                    text: format!("w{i}"),
                    unsure: false,
                }
            })
            .collect();
        Speech {
            words,
            loudness: Vec::new(),
            quiet: Vec::new(),
            heard: vec![span(0.0, 20.0)],
            finished: true,
        }
    }

    struct World {
        project: Project,
        library: Library,
        media: MediaId,
    }

    fn world() -> World {
        let mut project = Project::new("t");
        let mut library = Library::default();
        let media = apply(
            &mut project,
            &library,
            By::PERSON,
            &Command::AddMedia {
                media: Media {
                    id: MediaId(0),
                    name: "talk.mp4".into(),
                    path: "x".into(),
                    fingerprint: "x".into(),
                    kind: MediaKind::Video {
                        length: seconds(20.0),
                        rate: Rate::THIRTY,
                        width: 1280,
                        height: 720,
                        has_sound: true,
                    },
                    word_fixes: vec![],
                },
            },
        )
        .unwrap()
        .media[0];
        library.speech.insert(media, std::sync::Arc::new(speech()));
        apply(
            &mut project,
            &library,
            By::PERSON,
            &Command::Insert {
                timeline: T,
                pieces: vec![NewPiece {
                    source: Source::Media(media),
                    span: span(0.0, 10.0),
                }],
                at: InsertAt::End,
                slice: None,
            },
        )
        .unwrap();
        World {
            project,
            library,
            media,
        }
    }

    impl World {
        fn t(&self) -> &Timeline {
            self.project.timeline(T).unwrap()
        }

        fn captions(&self) -> Vec<Caption> {
            let t = self.t();
            captions::captions(&self.project, &self.library, t, &lay_out(t))
        }

        fn run(&mut self, commands: &[Command]) {
            for c in commands {
                apply(&mut self.project, &self.library, By::PERSON, c).unwrap();
            }
        }

        /// Everything the screen is built from, with the window 1000 px wide at `ppf` pixels a frame.
        fn scene(&self, ppf: f64) -> (Scene, Strip, View) {
            let t = self.t();
            let layout = lay_out(t);
            let strip = strip(t, layout.length, 1.0);
            let view = View {
                from: 0.0,
                pixels_per_frame: ppf,
                width: 1000.0,
                squeeze: 1.0,
            };
            let scene = scene::build(
                &self.project,
                t,
                &layout,
                &strip,
                &Marks::default(),
                &self.captions(),
            );
            (scene, strip, view)
        }

        /// The change of the project as undo sees it, played backwards.
        fn undo(&mut self, before: &Project) {
            let changes = change::compare(before, &self.project);
            change::play(&mut self.project, &change::reversed(&changes));
        }
    }

    fn item(lane: LaneKind, what: What, at: i64, length: i64) -> Command {
        Command::AddItem {
            timeline: T,
            item: Item {
                id: ItemId(0),
                lane,
                row: 0,
                start: Anchor::Timeline(Frames(at)),
                end: End::After(Frames(length)),
                what,
                by_hand: vec![],
                inside: None,
            },
        }
    }

    fn sound_of(media: MediaId) -> What {
        What::Sound {
            media,
            from: Ticks::ZERO,
            volume: 100,
            fade_in: Frames::ZERO,
            fade_out: Frames::ZERO,
            talk_percent: 100,
            under_talk_percent: 100,
        }
    }

    fn text() -> What {
        What::Text {
            text: "hello".into(),
            look: TextLook::default(),
            place: Place::default(),
            enter: Motion::default(),
            leave: Motion::default(),
        }
    }

    // ---- Captions ----

    #[test]
    fn a_caption_is_found_by_a_click_with_its_clip_and_words() {
        let w = world();
        let captions = w.captions();
        assert_eq!(captions.len(), 2, "{captions:?}");
        // 10 px a frame: each caption is wide enough to be drawn one by one.
        let (scene, strip, view) = w.scene(10.0);
        assert!(!scene.captions_are_a_band(0.0, view.place(view.width), 10.0));
        for caption in &captions {
            let x = view.x_of(caption.from.0 as f64 + 3.0);
            let hit = scene.hit(LaneKind::Captions, &view, &strip, x, 10.0, 26.0);
            assert_eq!(
                hit,
                Hit::Caption(
                    caption.clip,
                    caption.words.first().unwrap().key,
                    caption.words.last().unwrap().key
                )
            );
        }
        // Between them there is nothing.
        let gap = view.x_of(captions[0].to.0 as f64 + 1.0);
        assert_eq!(
            scene.hit(LaneKind::Captions, &view, &strip, gap, 10.0, 26.0),
            Hit::Empty
        );
    }

    #[test]
    fn deleting_a_caption_hides_it_once_and_undo_shows_it() {
        let mut w = world();
        let before = w.project.clone();
        let captions = w.captions();
        let first = &captions[0];
        let (a, b) = (first.words[0].key, first.words.last().unwrap().key);
        let s = Selection {
            caption: Some((first.clip, a, b)),
            ..Selection::default()
        };
        let removal = plan(&s, w.t(), &captions, false).unwrap();
        assert_eq!(removal.commands.len(), 1);
        w.run(&removal.commands);
        let after = w.captions();
        assert_eq!(after.len(), 1);
        assert_ne!(after[0].words[0].key, a);
        // The same chosen caption again, as after a double press: there is nothing to hide, so
        // nothing is sent, and the caption does not come back.
        assert_eq!(plan(&s, w.t(), &after, false), None);
        assert_eq!(w.captions().len(), 1);
        w.undo(&before);
        assert_eq!(w.captions().len(), 2);
    }

    #[test]
    fn a_caption_goes_alone_and_its_clip_stays() {
        let mut w = world();
        let captions = w.captions();
        let c = &captions[1];
        let s = Selection {
            caption: Some((c.clip, c.words[0].key, c.words.last().unwrap().key)),
            ..Selection::default()
        };
        let removal = plan(&s, w.t(), &captions, false).unwrap();
        w.run(&removal.commands);
        assert_eq!(w.t().main.len(), 1);
        assert_eq!(w.captions().len(), 1);
        assert_eq!(w.captions()[0].words[0].text, "w0");
    }

    #[test]
    fn in_a_band_a_click_still_chooses_the_one_caption_under_it() {
        let w = world();
        let captions = w.captions();
        // 0.5 px a frame: each caption is a few pixels wide, so they are drawn as a band.
        let (scene, strip, view) = w.scene(0.5);
        assert!(scene.captions_are_a_band(0.0, view.place(view.width), 0.5));
        for caption in &captions {
            let key = |c: &Caption| (c.words.first().unwrap().key, c.words.last().unwrap().key);
            let (first, last) = key(caption);
            let middle = view.x_of((caption.from.0 + caption.to.0) as f64 / 2.0);
            assert_eq!(
                scene.hit(LaneKind::Captions, &view, &strip, middle, 10.0, 26.0),
                Hit::Caption(caption.clip, first, last)
            );
        }
        // Far from any caption there is nothing to choose.
        assert_eq!(
            scene.hit(LaneKind::Captions, &view, &strip, 900.0, 10.0, 26.0),
            Hit::Empty
        );
        // Zoomed far out a caption is under one pixel: a click one pixel beside it still finds it.
        let (scene, strip, view) = w.scene(0.02);
        let c = &captions[1];
        let x = view.x_of(c.to.0 as f64) + 2.0;
        assert!(matches!(
            scene.hit(LaneKind::Captions, &view, &strip, x, 10.0, 26.0),
            Hit::Caption(clip, ..) if clip == c.clip
        ));
    }

    #[test]
    fn only_the_name_of_the_row_chooses_all_captions_and_delete_turns_them_off() {
        let mut w = world();
        let s = Selection {
            whole: Some(Whole::Lane(LaneKind::Captions)),
            ..Selection::default()
        };
        let before = w.project.clone();
        let removal = plan(&s, w.t(), &w.captions(), false).unwrap();
        assert_eq!(removal.commands.len(), 1);
        w.run(&removal.commands);
        assert!(!w.t().captions.on);
        assert!(w.captions().is_empty());
        // Nothing left to turn off.
        assert_eq!(plan(&s, w.t(), &[], false), None);
        w.undo(&before);
        assert!(w.t().captions.on);
        assert_eq!(w.captions().len(), 2);
        // The words and the clip were never touched.
        assert_eq!(w.t().main, before.timeline(T).unwrap().main);
    }

    #[test]
    fn what_is_drawn_and_what_is_clicked_agree_at_every_zoom() {
        let w = world();
        let captions = w.captions();
        for ppf in [0.05, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0] {
            let (scene, strip, view) = w.scene(ppf);
            for c in &captions {
                let middle = view.x_of((c.from.0 + c.to.0) as f64 / 2.0);
                let hit = scene.hit(LaneKind::Captions, &view, &strip, middle, 10.0, 26.0);
                assert!(
                    matches!(hit, Hit::Caption(clip, first, _) if clip == c.clip && first == c.words[0].key),
                    "{ppf}: {hit:?}"
                );
            }
        }
    }

    #[test]
    fn things_that_do_not_overlap_in_time_share_a_row_whatever_their_drawn_width() {
        let mut w = world();
        let flash = |at| item(LaneKind::Effects, What::Flash { strength: 0.5 }, at, 20);
        // Five short ones apart in time, and a sixth on top of the first.
        w.run(&[
            flash(10),
            flash(100),
            flash(200),
            flash(300),
            flash(400),
            flash(15),
        ]);
        for ppf in [0.01, 1.0, 10.0] {
            let (scene, ..) = w.scene(ppf);
            let rows: Vec<u8> = scene.lanes[&LaneKind::Effects]
                .iter()
                .map(|b| b.row)
                .collect();
            assert_eq!(
                rows.iter().filter(|r| **r == 0).count(),
                5,
                "{ppf}: {rows:?}"
            );
            assert_eq!(scene.rows_of(LaneKind::Effects), 2, "{ppf}");
        }
        // With nothing overlapping, the lane has one row.
        let mut w = world();
        w.run(&[
            item(LaneKind::Effects, What::Flash { strength: 0.5 }, 10, 20),
            item(LaneKind::Effects, What::Flash { strength: 0.5 }, 30, 20),
        ]);
        assert_eq!(w.scene(0.01).0.rows_of(LaneKind::Effects), 1);
    }

    // ---- Words of a caption ----

    #[test]
    fn fixing_the_words_changes_the_text_and_nothing_else() {
        let mut w = world();
        let before_main = w.t().main.clone();
        let c = w.captions()[0].clone();
        let (from, to) = (c.from, c.to);
        let media = w.project.media(w.media).unwrap().clone();
        let fix = fix_words(&media, &c, "  hello   there ").unwrap();
        assert_eq!(fix_words(&media, &c, &c.text()), None);
        assert_eq!(fix_words(&media, &c, "   "), None);
        w.run(&[fix]);
        let after = w.captions();
        assert_eq!(after[0].text(), "hello there");
        assert_eq!(w.t().main, before_main);
        assert_eq!((after[0].from, after[0].to), (from, to));
        // The chosen caption is still found by where it starts.
        assert!(find_caption(&after, c.clip, c.words[0].key).is_some());
    }

    // ---- Clips, stretches, items, lanes ----

    #[test]
    fn deleting_a_chosen_clip_and_a_chosen_stretch_deletes_clips() {
        let mut w = world();
        let clip = w.t().main[0].id;
        let s = Selection {
            clips: vec![clip],
            ..Selection::default()
        };
        let before = w.project.clone();
        let removal = plan(&s, w.t(), &[], false).unwrap();
        w.run(&removal.commands);
        assert!(w.t().main.iter().all(|c| !c.is_live()));
        w.undo(&before);
        assert!(w.t().main[0].is_live());

        // A stretch: its clips are in it, and it is chosen as those clips and its name.
        w.run(&[Command::AddSlices {
            timeline: T,
            slices: vec![Slice {
                id: SliceId(0),
                name: "0:00 to 0:10".into(),
                why: String::new(),
                source: None,
                state: SliceState::Kept,
                by_hand: vec![],
            }],
        }]);
        let slice = w.t().slices[0].id;
        std::sync::Arc::make_mut(&mut w.project.timelines[0]).main[0].slice = Some(slice);
        let (scene, strip, view) = w.scene(1.0);
        let x = view.x_of(scene.stretches[0].from) + 3.0;
        assert_eq!(
            scene.hit_row(Row::Stretches, &view, &strip, x, 5.0, 16.0),
            Hit::Stretch(slice)
        );
        let chosen = Selection {
            clips: w
                .t()
                .main
                .iter()
                .filter(|c| c.is_live() && c.slice == Some(slice))
                .map(|c| c.id)
                .collect(),
            slice: Some(slice),
            ..Selection::default()
        };
        assert_eq!(chosen.clips.len(), 1);
        let before = w.project.clone();
        w.run(&plan(&chosen, w.t(), &[], false).unwrap().commands);
        assert!(w.t().main.iter().all(|c| !c.is_live()));
        assert!(lay_out(w.t()).slice(w.t(), slice).is_none());
        w.undo(&before);
        assert!(lay_out(w.t()).slice(w.t(), slice).is_some());
    }

    #[test]
    fn text_overlay_effects_music_and_sound_effects_are_clicked_and_deleted() {
        let mut w = world();
        let sound = |m: MediaId| sound_of(m);
        w.run(&[
            item(LaneKind::Text, text(), 10, 60),
            item(LaneKind::Music, sound(w.media), 20, 90),
            item(LaneKind::SoundEffects, sound(w.media), 30, 40),
        ]);
        let lanes = [LaneKind::Text, LaneKind::Music, LaneKind::SoundEffects];
        for lane in lanes {
            let (scene, strip, view) = w.scene(5.0);
            let blocks = scene.lanes.get(&lane).unwrap_or_else(|| panic!("{lane:?}"));
            let block = &blocks[0];
            let x = view.x_of((block.from + block.to) / 2.0);
            let row_h = 30.0;
            let hit = scene.hit(lane, &view, &strip, x, row_h / 2.0, row_h);
            let Hit::Item(id) = hit else {
                panic!("{lane:?}: {hit:?}");
            };
            let before = w.project.clone();
            let s = Selection {
                items: vec![id],
                ..Selection::default()
            };
            let removal = plan(&s, w.t(), &[], false).unwrap();
            w.run(&removal.commands);
            assert!(w.t().item(id).is_none(), "{lane:?}");
            w.undo(&before);
            assert!(w.t().item(id).is_some(), "{lane:?} undone");
            // And with the lane's name: everything on it goes, and nothing on the other lanes.
            let named = Selection {
                whole: Some(Whole::Lane(lane)),
                ..Selection::default()
            };
            let removal = plan(&named, w.t(), &[], false).unwrap();
            w.run(&removal.commands);
            assert!(w.t().items.iter().all(|i| i.lane != lane), "{lane:?}");
            assert!(!w.t().items.is_empty() || lane == LaneKind::SoundEffects);
            w.undo(&before);
        }
        assert_eq!(w.t().items.len(), 3);
    }

    #[test]
    fn effects_and_overlays_on_their_lanes_can_be_chosen_and_removed() {
        let mut w = world();
        let clip = w.t().main[0].id;
        let _ = clip;
        w.run(&[
            item(LaneKind::Effects, What::Flash { strength: 0.5 }, 10, 60),
            item(
                LaneKind::Overlay,
                What::Picture {
                    media: w.media,
                    from: Ticks::ZERO,
                    place: Place::default(),
                    crop: Crop::default(),
                    volume: 100,
                    enter: Motion::default(),
                    leave: Motion::default(),
                    moves: Vec::new(),
                    path: Vec::new(),
                    face: None,
                },
                40,
                60,
            ),
        ]);
        for lane in [LaneKind::Effects, LaneKind::Overlay] {
            let (scene, strip, view) = w.scene(5.0);
            let block = &scene.lanes[&lane][0];
            let x = view.x_of((block.from + block.to) / 2.0);
            let Hit::Item(id) = scene.hit(lane, &view, &strip, x, 15.0, 30.0) else {
                panic!("{lane:?} not clicked");
            };
            let before = w.project.clone();
            let s = Selection {
                items: vec![id],
                ..Selection::default()
            };
            w.run(&plan(&s, w.t(), &[], false).unwrap().commands);
            assert!(w.t().item(id).is_none(), "{lane:?}");
            w.undo(&before);
            let named = Selection {
                whole: Some(Whole::Lane(lane)),
                ..Selection::default()
            };
            w.run(&plan(&named, w.t(), &[], false).unwrap().commands);
            assert!(w.t().items.iter().all(|i| i.lane != lane), "{lane:?}");
            w.undo(&before);
        }
    }

    #[test]
    fn main_is_never_emptied_by_its_name() {
        let w = world();
        let named = Selection {
            whole: Some(Whole::Lane(LaneKind::Main)),
            ..Selection::default()
        };
        assert_eq!(plan(&named, w.t(), &[], false), None);
        assert_eq!(clear_lane(w.t(), LaneKind::Main), None);
    }

    #[test]
    fn everything_chosen_goes_in_one_step() {
        let mut w = world();
        w.run(&[item(LaneKind::Text, text(), 10, 60)]);
        let id = w.t().items[0].id;
        let clip = w.t().main[0].id;
        let s = Selection {
            clips: vec![clip],
            items: vec![id],
            ..Selection::default()
        };
        let removal = plan(&s, w.t(), &[], false).unwrap();
        assert_eq!(removal.commands.len(), 2);
    }

    // ---- A highlighted stretch ----

    #[test]
    fn delete_on_a_highlighted_stretch_takes_that_time_out_of_every_lane_in_one_undo_step() {
        let mut w = world();
        w.run(&[
            item(LaneKind::Text, text(), 10, 30),
            item(LaneKind::Text, text(), 70, 20),
            item(LaneKind::Effects, What::Flash { strength: 0.5 }, 90, 120),
        ]);
        let before = w.project.clone();
        let words_before = w.captions().iter().map(Caption::text).collect::<Vec<_>>();
        // Frames 60 to 120 of the 300 in the reel: the second title is wholly inside.
        let s = Selection {
            stretch: Some((Frames(60), Frames(120))),
            clips: vec![w.t().main[0].id],
            ..Selection::default()
        };
        let removal = plan(&s, w.t(), &[], false).unwrap();
        assert_eq!(removal.commands.len(), 1, "one command, one undo step");
        assert!(matches!(
            removal.commands[0],
            Command::DeleteRange { from: Frames(60), to: Frames(120), .. }
        ));
        w.run(&removal.commands);
        let layout = lay_out(w.t());
        assert_eq!(layout.main_length, Frames(240));
        // The title before stays; the one inside is gone; the effect is cut at the edge and moves up.
        let placed: Vec<(i64, i64)> = layout.items.iter().map(|p| (p.from.0, p.to.0)).collect();
        assert_eq!(placed, vec![(10, 40), (60, 150)]);
        assert_ne!(
            w.captions().iter().map(Caption::text).collect::<Vec<_>>(),
            words_before
        );
        w.undo(&before);
        assert_eq!(w.t(), before.timeline(T).unwrap().as_ref());
    }

    #[test]
    fn a_highlight_with_no_length_deletes_nothing() {
        let w = world();
        let s = Selection {
            stretch: Some((Frames(60), Frames(60))),
            ..Selection::default()
        };
        assert_eq!(plan(&s, w.t(), &[], false), None);
    }

    // ---- Raw footage ----

    fn with_raw() -> World {
        let mut w = world();
        w.run(&[Command::AddRaw {
            timeline: T,
            part: RawPart {
                media: w.media,
                span: span(10.0, 20.0),
            },
        }]);
        w
    }

    #[test]
    fn a_dragged_range_of_raw_footage_is_taken_off_and_the_file_is_not_touched() {
        let mut w = with_raw();
        let before = w.project.clone();
        let s = Selection {
            raw: Some((w.media, span(12.0, 14.0))),
            ..Selection::default()
        };
        let removal = plan(&s, w.t(), &[], false).unwrap();
        w.run(&removal.commands);
        let raw = &w.t().raw;
        assert_eq!(raw.len(), 2);
        assert_eq!(raw[0].span, span(10.0, 12.0));
        assert_eq!(raw[1].span, span(14.0, 20.0));
        assert_eq!(w.project.media, before.media);
        w.undo(&before);
        assert_eq!(w.t().raw, before.timeline(T).unwrap().raw);
    }

    #[test]
    fn a_click_on_the_raw_part_chooses_all_of_it() {
        let mut w = with_raw();
        let (scene, strip, view) = w.scene(1.0);
        let raw = scene.main.last().unwrap();
        let x = view.x_of(raw.from) + 5.0;
        let Hit::Raw { index, .. } = scene.hit(LaneKind::Main, &view, &strip, x, 30.0, 72.0) else {
            panic!("not raw");
        };
        let s = Selection {
            whole: Some(Whole::Raw(index)),
            ..Selection::default()
        };
        // The reel is not touched.
        let reel = w.t().main.clone();
        let removal = plan(&s, w.t(), &[], false).unwrap();
        w.run(&removal.commands);
        assert!(w.t().raw.is_empty());
        assert_eq!(w.t().main, reel);
        // A chosen raw part that is gone does nothing.
        assert_eq!(plan(&s, w.t(), &[], false), None);
    }
}
