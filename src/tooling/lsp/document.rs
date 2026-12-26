use std::collections::HashMap;

/// Represents a scroll
pub struct Document {
    // The version number of the scroll, which is incremented with each change
    pub version: i32,

    // The content of the scroll
    pub text: String,
}

/// All open scrolls
pub struct DocumentStore {
    documents: HashMap<String, Document>,
}

impl DocumentStore {
    pub fn new() -> Self {
        DocumentStore {
            documents: HashMap::new(),
        }
    }

    pub fn open_document(&mut self, uri: String, version: i32, text: String) {
        let document = Document { version, text };
        self.documents.insert(uri, document);
    }

    pub fn change_document(&mut self, uri: &str, version: i32, text: String) {
        if let Some(document) = self.documents.get_mut(uri) {
            if version <= document.version {
                // Ignore changes with an older or equal version
                return;
            }
            document.version = version;
            document.text = text;
        }
    }

    pub fn get_document(&self, uri: &str) -> Option<&Document> {
        self.documents.get(uri)
    }

    pub fn remove_document(&mut self, uri: &str) {
        self.documents.remove(uri);
    }
}
