//! What stands in the window while the data is not there, and when it cannot be used.

use super::HERE;
use crate::desk::Trouble;

pub const WAITING: &str = "Opening your sources";
pub const WAITING_FOR: &str = "The disk has not answered yet.";

pub const COPY_PATH: &str = "Copy its path";

/// What happened, and then what to do about it.
pub fn words(trouble: Trouble) -> (&'static str, String) {
    let (title, then) = match trouble {
        Trouble::InUse => (
            "Tandem is already open",
            "Two at once would overwrite each other’s data, so this one stays empty. Go to the other window. If it \
             does not react, or you have just closed it, make sure that it has ended and start Tandem again.",
        ),
        Trouble::Newer => (
            "Your data is from a newer Tandem",
            "This version cannot read it and has changed nothing. Install the newest Tandem, and your sources are \
             there again.",
        ),
        Trouble::Damaged => (
            "Your sources could not be read",
            // Usually it is set aside and the window opens, see `strings/storage.rs`.
            "The file that holds them is damaged, and Tandem has left it where it is. Your databases are not affected. \
             If you have a backup of the folder below, put it back. To start anew, move tandem.db and tandem.db-wal \
             out of it, both together. Then start Tandem again. Without a backup you add your sources and their \
             passwords once more.",
        ),
        Trouble::NotUpgraded => (
            "Your data does not fit this version",
            "Tandem could not bring it from the version before to this one, and has left it as it was. Install the \
             version you had before, and your sources are there again.",
        ),
        Trouble::NotPrivate => (
            "Others can read the folder for your data",
            "Tandem would keep there where your databases are, and could not close the folder to others. Make \
             yourself its owner and take away the access of everybody else. Or name a folder of your own in \
             TANDEM_DATA_DIR. Then start Tandem again.",
        ),
        Trouble::NotReadable => (
            "The folder with your data cannot be read",
            // A disk that can only be read ends here too, because nothing can be locked there.
            "Nothing was changed. Look whether its disk is connected and can be written, and whether the folder and \
             the files in it belong to you. Then start Tandem again.",
        ),
        Trouble::NotWritable => (
            "The folder for your data cannot be written",
            "Tandem has not started, because nothing you do would be kept. Look whether the disk is full, and whether \
             the folder and the files in it belong to you. Then start Tandem again.",
        ),
        Trouble::NoFolder => (
            "There is no folder for your data",
            "The environment has no HOME, so Tandem does not know where your data is. Set HOME, or name a folder in \
             TANDEM_DATA_DIR. Then start Tandem again.",
        ),
        Trouble::Broken => {
            return (
                "Tandem could not open your data",
                format!(
                    "This is a fault in Tandem and not on {HERE}. The file tandem.log in the folder below says where \
                     it happened. Start Tandem again."
                ),
            );
        }
    };
    (title, then.to_owned())
}
