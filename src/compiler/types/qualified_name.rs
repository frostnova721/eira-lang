/// A name together with the scroll it was declared in. `scroll` is empty for the main scroll.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct QualifiedName {
    pub scroll: String,
    pub name: String,
}

impl QualifiedName {
    pub fn new(scroll: &str, name: &str) -> Self {
        QualifiedName {
            scroll: scroll.to_string(),
            name: name.to_string(),
        }
    }

    /// `sdk.net.Response`, or just `Response` in the main scroll.
    pub fn full(&self) -> String {
        if self.scroll.is_empty() {
            self.name.clone()
        } else {
            format!("{}.{}", self.scroll, self.name)
        }
    }
}
