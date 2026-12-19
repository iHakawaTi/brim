//! The shelf: a short list of files and snippets of text you drop on the top
//! edge to carry somewhere else. Only paths are kept, never copies of files.

use std::path::PathBuf;

pub const MAX_ITEMS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    File(PathBuf),
    Text(String),
}

impl Item {
    /// The name shown on the shelf card.
    pub fn title(&self) -> String {
        match self {
            Item::File(p) => {
                // Split on both separators so this behaves the same everywhere.
                let full = p.to_string_lossy();
                let name = full
                    .trim_end_matches(['\\', '/'])
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&full);
                if name.is_empty() {
                    full.into_owned()
                } else {
                    name.to_string()
                }
            }
            Item::Text(t) => {
                let one_line: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
                let mut s: String = one_line.chars().take(40).collect();
                if one_line.chars().count() > 40 {
                    s.push('…');
                }
                s
            }
        }
    }

    /// A short second line: the file's type or "Text".
    pub fn kind(&self) -> String {
        match self {
            Item::File(_) => match self.extension() {
                Some(e) => format!("{} file", e.to_uppercase()),
                None => "Folder or file".into(),
            },
            Item::Text(t) => format!("Text, {} characters", t.chars().count()),
        }
    }

    fn extension(&self) -> Option<String> {
        match self {
            Item::File(_) => {
                let t = self.title();
                let (stem, ext) = t.rsplit_once('.')?;
                (!stem.is_empty() && !ext.is_empty() && ext.len() <= 8).then(|| ext.to_string())
            }
            Item::Text(_) => None,
        }
    }

    pub fn is_image(&self) -> bool {
        self.extension()
            .map(|e| {
                ["png", "jpg", "jpeg", "gif", "bmp", "webp"].contains(&e.to_lowercase().as_str())
            })
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shelf {
    /// Newest first.
    pub items: Vec<Item>,
}

impl Shelf {
    /// Add items to the front. Duplicates move to the front instead of
    /// appearing twice, and the oldest fall off past the limit.
    pub fn add(&mut self, new: impl IntoIterator<Item = Item>) -> usize {
        let mut added = 0;
        let mut incoming: Vec<Item> = new
            .into_iter()
            .filter(|i| !matches!(i, Item::Text(t) if t.trim().is_empty()))
            .collect();
        incoming.reverse();
        for item in incoming {
            self.items.retain(|x| x != &item);
            self.items.insert(0, item);
            added += 1;
        }
        self.items.truncate(MAX_ITEMS);
        added
    }

    pub fn remove(&mut self, index: usize) -> Option<Item> {
        (index < self.items.len()).then(|| self.items.remove(index))
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    /// One item per line: "F<tab>path" or "T<tab>text" with \n, \t and \\
    /// escaped. Used only when "Keep after restart" is on.
    pub fn save(&self) -> String {
        let mut out = String::new();
        for i in &self.items {
            match i {
                Item::File(p) => out.push_str(&format!("F\t{}\n", escape(&p.to_string_lossy()))),
                Item::Text(t) => out.push_str(&format!("T\t{}\n", escape(t))),
            }
        }
        out
    }

    pub fn load(text: &str) -> Shelf {
        let mut items = Vec::new();
        for line in text.lines() {
            match line.split_once('\t') {
                Some(("F", p)) if !p.is_empty() => {
                    items.push(Item::File(PathBuf::from(unescape(p))))
                }
                Some(("T", t)) if !t.is_empty() => items.push(Item::Text(unescape(t))),
                _ => {}
            }
        }
        items.truncate(MAX_ITEMS);
        Shelf { items }
    }
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "")
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(o) => {
                    out.push('\\');
                    out.push(o);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(p: &str) -> Item {
        Item::File(PathBuf::from(p))
    }

    #[test]
    fn newest_first_without_duplicates() {
        let mut s = Shelf::default();
        s.add([f("a.txt"), f("b.txt")]);
        assert_eq!(s.items, vec![f("a.txt"), f("b.txt")]);
        s.add([f("c.txt")]);
        s.add([f("b.txt")]);
        assert_eq!(s.items, vec![f("b.txt"), f("c.txt"), f("a.txt")]);
    }

    #[test]
    fn keeps_at_most_ten() {
        let mut s = Shelf::default();
        for i in 0..15 {
            s.add([f(&format!("{i}.txt"))]);
        }
        assert_eq!(s.items.len(), MAX_ITEMS);
        assert_eq!(s.items[0], f("14.txt"));
        assert_eq!(s.items[9], f("5.txt"));
    }

    #[test]
    fn empty_text_is_ignored() {
        let mut s = Shelf::default();
        assert_eq!(s.add([Item::Text("   ".into())]), 0);
        assert!(s.items.is_empty());
    }

    #[test]
    fn remove_and_clear() {
        let mut s = Shelf::default();
        s.add([f("a"), f("b")]);
        assert_eq!(s.remove(5), None);
        assert_eq!(s.remove(0), Some(f("a")));
        s.clear();
        assert!(s.items.is_empty());
    }

    #[test]
    fn save_and_load_round_trip() {
        let mut s = Shelf::default();
        s.add([
            f("C:\\Users\\me\\Report 1.pdf"),
            Item::Text("two\nlines\tand a \\ slash".into()),
        ]);
        let text = s.save();
        assert_eq!(text.lines().count(), 2);
        assert_eq!(Shelf::load(&text), s);
        assert_eq!(Shelf::load("garbage\nX\tnope\nF\t\n"), Shelf::default());
    }

    #[test]
    fn titles_and_kinds() {
        assert_eq!(f("C:\\a\\Report.PDF").title(), "Report.PDF");
        assert_eq!(f("C:\\a\\Report.PDF").kind(), "PDF file");
        let long = Item::Text("word ".repeat(20));
        assert!(long.title().ends_with('…'));
        assert_eq!(long.title().chars().count(), 41);
        assert_eq!(Item::Text("hi there".into()).kind(), "Text, 8 characters");
        assert!(f("x.JPG").is_image());
        assert!(!f("x.txt").is_image());
    }
}
