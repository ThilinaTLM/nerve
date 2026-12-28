//! The Trash of macOS, through `NSFileManager`.

use std::io;

use objc2::rc::autoreleasepool;
use objc2_foundation::{NSFileManager, NSString, NSURL};

/// Moves each path into the Trash. A symbolic link moves itself, not its target.
pub(super) fn trash(paths: &[String]) -> io::Result<()> {
    for path in paths {
        // False for a link to a folder: a URL that names a folder follows the link.
        let directory = std::fs::symlink_metadata(path)?.is_dir();
        autoreleasepool(|_| {
            let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(path), directory);
            NSFileManager::defaultManager()
                .trashItemAtURL_resultingItemURL_error(&url, None)
                .map_err(|error| io::Error::other(error.localizedDescription().to_string()))
        })?;
    }
    Ok(())
}
