use serde::Deserialize;
use std::collections::HashMap;
use std::io::ErrorKind::InvalidInput;
use std::{fs, path};
use std::path::{Path, PathBuf};

#[derive(Deserialize, Debug, Clone)]
pub struct RelicSpec {
    pub path: PathBuf,
}

#[derive(Deserialize, Debug)]
pub struct EssenceConfig {
    /// Information about the project
    pub archive: ArchiveConfig,

    /// Dependencies specified in essence.toml
    #[serde(default)]
    pub relics: HashMap<String, RelicSpec>,
}

/// Information about the project root
#[derive(Deserialize, Debug)]
pub struct ArchiveConfig {
    pub name: String,
    pub incarnation: String,
    pub entry: Option<String>,
    pub root: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Project {
    pub name: String,
    pub incarnation: String,
    pub entry_point: Option<String>,
    pub root_dir: String,
    pub relics: HashMap<String, PathBuf>,
}

impl Project {
    pub fn new(name: String) -> Self {
        Self {
            name,
            incarnation: String::new(),
            entry_point: None,
            root_dir: String::new(),
            relics: HashMap::new(),
        }
    }

    pub fn load_from_toml(file_path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let manifest_path = path::absolute(file_path)?;
        let content = fs::read_to_string(&manifest_path)?;
        let config: EssenceConfig = toml::from_str(&content)?;

        let manifest_dir = manifest_path.parent().ok_or_else(|| {
            std::io::Error::new(InvalidInput, "essence.toml has no parent?!")
        })?;

        let relics = config.relics.into_iter().map(|(name, spec)| {
            (name, manifest_dir.join(spec.path))
        }).collect();

        Ok(Self {
            name: config.archive.name,
            incarnation: config.archive.incarnation,
            entry_point: config.archive.entry,
            root_dir: config.archive.root.unwrap_or_else(|| ".".to_string()),
            relics: relics,
        })
    }

    // This function takes the starting path and crawls upwards looking for essence.toml
    pub fn find_root(start_path: &Path) -> Option<PathBuf> {
        let mut current_dir = if start_path.is_file() {
            start_path.parent().unwrap_or(Path::new("")).to_path_buf()
        } else {
            start_path.to_path_buf()
        };

        if current_dir.as_os_str().is_empty() {
            current_dir = PathBuf::from(".");
        }

        loop {
            let potential_config = current_dir.join("essence.toml");

            if potential_config.exists() {
                return Some(potential_config); // Found it!
            }
            if !current_dir.pop() {
                break;
            }
        }

        None // No config found 
    }

    pub fn relic_path(&self, name: &str) -> Option<&Path> {
        self.relics.get(name).map(PathBuf::as_path)
    }

    /// A manifest-less relic points directly at its scrolls.
    pub(crate) fn relic_root(directory: &Path) -> Result<PathBuf, String> {
        let manifest = directory.join("essence.toml");
        let content = match fs::read_to_string(&manifest) {
            Ok(content) => content,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(directory.to_path_buf());
            }
            Err(error) => return Err(format!("Cannot read '{}': {error}", manifest.display())),
        };
        let config: EssenceConfig = toml::from_str(&content)
            .map_err(|error| format!("Invalid '{}': {error}", manifest.display()))?;
        Ok(directory.join(config.archive.root.as_deref().unwrap_or(".")))
    }

    // pub fn add_file(&mut self, file_path: String) {
    //     self.files.push(file_path);
    // }

    // pub fn add_dependency(&mut self, name: String, version: String) {
    //     self.dependencies.insert(name, version);
    // }
}
