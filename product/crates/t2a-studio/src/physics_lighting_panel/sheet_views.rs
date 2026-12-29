use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

pub(crate) struct SheetViews {
    directory: PathBuf,
    frames: Vec<PathBuf>,
}

impl SheetViews {
    pub(crate) fn create(directory: PathBuf) -> io::Result<Self> {
        fs::create_dir(&directory)?;
        Ok(Self { directory, frames: Vec::new() })
    }

    pub(super) fn directory(&self) -> &Path {
        &self.directory
    }

    pub(crate) fn create_frame(&mut self, name: &str) -> io::Result<File> {
        if Path::new(name).file_name() != Some(std::ffi::OsStr::new(name)) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Expected a frame name"));
        }
        let path = self.directory.join(name);
        let file = File::create_new(&path)?;
        self.frames.push(path);
        Ok(file)
    }
}

impl Drop for SheetViews {
    fn drop(&mut self) {
        for frame in &self.frames {
            if let Err(error) = fs::remove_file(frame) {
                tracing::warn!("Could not remove temporary frame {}: {error}", frame.display());
            }
        }
        if let Err(error) = fs::remove_dir(&self.directory) {
            tracing::warn!("Could not remove temporary views {}: {error}", self.directory.display());
        }
    }
}
