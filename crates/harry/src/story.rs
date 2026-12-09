//! The world's story pictures as the port offers them on their own (the
//! Ouro ports' rule 3, as Quagmire lists its story sequences): in the
//! level selection at their places between the levels, and in the main
//! menu for the level of the kept game.
//!
//! A level's info #6 is the story scrolled before it, info #5 the one
//! after it (`GameLoop`, `UpLevel`; NOTES.md, "Sequences"). After the
//! world's last level `UpLevel` plays `Win` instead of info #5, so the last
//! level's story after it is the world's ending. A story is unlocked once
//! the level before it is done (the first level's story before it always
//! is), so it does not tell what comes before it is played.

use harry_data::GameData;

/// A story, by the level it belongs to (0-based).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Story {
    /// Scrolled before the level starts (info #6)
    Before(usize),
    /// Scrolled after the level is done (info #5)
    After(usize),
    /// The world's end (`Win`), after its last level
    End,
}

/// A row of the level selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Level(usize),
    Story(Story),
}

/// Whether the world has an ending to show (`Win` with a picture).
fn has_end(data: &GameData) -> bool {
    data.world.win_scroll != 0 || data.world.win_show != 0
}

/// The stories of level `level`, in the order they play.
pub fn of_level(data: &GameData, level: usize) -> Vec<Story> {
    let Some(l) = data.levels.get(level) else { return Vec::new() };
    let last = level + 1 == data.levels.len();
    let mut v = Vec::new();
    if l.info[6] != 0 {
        v.push(Story::Before(level));
    }
    if last {
        if has_end(data) {
            v.push(Story::End);
        }
    } else if l.info[5] != 0 {
        v.push(Story::After(level));
    }
    v
}

/// The level selection's rows: every level with its stories around it.
pub fn entries(data: &GameData) -> Vec<Entry> {
    let mut v = Vec::new();
    for level in 0..data.levels.len() {
        let stories = of_level(data, level);
        v.extend(stories.iter().filter(|s| matches!(s, Story::Before(_))).map(|&s| Entry::Story(s)));
        v.push(Entry::Level(level));
        v.extend(stories.iter().filter(|s| !matches!(s, Story::Before(_))).map(|&s| Entry::Story(s)));
    }
    v
}

/// The story's name in the level selection (the original names none).
pub fn title(story: Story) -> String {
    match story {
        Story::Before(0) => "Story: The Beginning".into(),
        Story::Before(n) => format!("Story: Before Level {}", n + 1),
        Story::After(n) => format!("Story: After Level {}", n + 1),
        Story::End => "Story: The End".into(),
    }
}

/// The level (1-based) that must be done for the story, if any.
pub fn needs(data: &GameData, story: Story) -> Option<usize> {
    match story {
        Story::Before(0) => None,
        Story::Before(n) => Some(n),
        Story::After(n) => Some(n + 1),
        Story::End => Some(data.levels.len()),
    }
}

/// Whether the story may be played, by the levels (1-based) `done`.
pub fn unlocked(data: &GameData, story: Story, done: impl Fn(usize) -> bool) -> bool {
    needs(data, story).is_none_or(done)
}

/// The picture shown for the story: its scrolled picture (`Win`'s
/// picture on the whole screen when it scrolls none).
pub fn picture(data: &GameData, story: Story) -> i16 {
    match story {
        Story::Before(n) => data.levels[n].info[6],
        Story::After(n) => data.levels[n].info[5],
        Story::End if data.world.win_scroll != 0 => data.world.win_scroll,
        Story::End => data.world.win_show,
    }
}

/// The steps that play the story.
pub fn steps(data: &GameData, story: Story) -> Vec<crate::scenes::Step> {
    match story {
        Story::End => crate::scenes::ending(&data.world),
        _ => crate::scenes::story(picture(data, story), &data.world),
    }
}

/// The level selection's preview of a story: the top of its picture in
/// a frame of the preview's shape (4:3), black around it.
pub fn preview(data: &GameData, story: Story) -> crate::render::Canvas {
    let mut c = crate::render::Canvas::new(400, 300, 255);
    if let Some(p) = data.world_pictures.get(&picture(data, story)) {
        // a wide picture (the ending's) shrinks into the frame by rows and
        // columns taken at even steps; a story's 400 columns fit as they are
        let step = p.width.div_ceil(400).max(1);
        let (w, h) = (p.width / step, (p.height / step).min(300));
        let left = (400 - w.min(400)) / 2;
        for y in 0..h {
            for x in 0..w.min(400) {
                if let Some(px) = p.get(x * step, y * step) {
                    c.set((left + x) as i32, y as i32, px);
                }
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Episode 1: the stories at their places (NOTES.md: before level 1
    /// and 11, after 3, 5, 6, 7, 10, 11 and 14, the ending after 15).
    #[test]
    fn episode_one_has_its_stories_between_the_levels() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let names: Vec<String> = entries(&data)
            .iter()
            .filter_map(|e| match e {
                Entry::Story(s) => Some(title(*s)),
                Entry::Level(_) => None,
            })
            .collect();
        assert_eq!(
            names,
            [
                "Story: The Beginning",
                "Story: After Level 3",
                "Story: After Level 5",
                "Story: After Level 6",
                "Story: After Level 7",
                "Story: After Level 10",
                "Story: Before Level 11",
                "Story: After Level 11",
                "Story: After Level 14",
                "Story: The End",
            ]
        );
        let e = entries(&data);
        assert_eq!(e.len(), 15 + 10);
        assert_eq!(e[0], Entry::Story(Story::Before(0)));
        assert_eq!(e[1], Entry::Level(0));
        assert_eq!(*e.last().unwrap(), Entry::Story(Story::End));
        assert_eq!(of_level(&data, 10), [Story::Before(10), Story::After(10)]);
        assert_eq!(of_level(&data, 1), []);
        // every story has its picture
        for s in e.iter().filter_map(|e| if let Entry::Story(s) = e { Some(*s) } else { None }) {
            assert!(data.world_pictures.contains_key(&picture(&data, s)), "{s:?}");
        }
    }

    #[test]
    fn a_story_opens_with_the_level_before_it() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let none = |_: usize| false;
        assert!(unlocked(&data, Story::Before(0), none));
        assert!(!unlocked(&data, Story::After(2), none));
        assert!(unlocked(&data, Story::After(2), |n| n == 3));
        assert!(!unlocked(&data, Story::Before(10), |n| n == 11));
        assert!(unlocked(&data, Story::Before(10), |n| n == 10));
        assert!(unlocked(&data, Story::End, |n| n == 15));
    }
}
