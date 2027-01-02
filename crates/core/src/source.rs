//! Where a link was clicked, as far as rules look at it.

/// The program in front at the click, and the title of its window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Source<'a> {
    pub app: Option<&'a str>,
    /// Can name people and documents, so it is never written down.
    pub title: Option<&'a str>,
}

impl<'a> From<Option<&'a str>> for Source<'a> {
    /// Only the program is known.
    fn from(app: Option<&'a str>) -> Self {
        Self { app, title: None }
    }
}
