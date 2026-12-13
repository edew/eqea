//! Com_InitJournaling: the `journal` cvar (0 off, 1 record, 2 replay) and
//! the two files, `journal.dat` and `journaldata.dat` in fs_homepath's game
//! directory, written and read through the filesystem as id's were. What
//! they record is q3host::journal's.
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use q3host::journal::{self, Io, Mode};
use q3shared::cvar::CvarCell;
use q3shared::error::ComResult;

use q3shared::{c, com_printf};

use crate::common::Com_StartupVariable;
use crate::cvar::{Cvar_Get, Cvar_Set};
use crate::files::{FileHandle, FS_FCloseFile, FS_FOpenFileRead, FS_FOpenFileWrite, FS_ForceFlush, FS_Read, FS_Write};

const CVAR_INIT: std::ffi::c_int = 16;

pub static com_journal: CvarCell = CvarCell::new();

/// A journal file as a filesystem handle
struct FsFile(FileHandle);

impl Io for FsFile {
    fn write(&mut self, data: &[u8]) {
        if !matches!(FS_Write(data, self.0), Ok(n) if n as usize == data.len()) {
            q3host::platform().error(c"journal: error writing to the journal file");
        }
    }
    fn read(&mut self, buf: &mut [u8]) -> bool {
        matches!(FS_Read(buf, self.0), Ok(n) if n as usize == buf.len())
    }
    fn flush(&mut self) {
        let _ = FS_ForceFlush(self.0);
    }
    fn close(&mut self) {
        let _ = FS_FCloseFile(self.0);
    }
    /// The handle is the engine's own (its filesystem state is copied with
    /// it): the same number is the copy's file
    fn boxed_clone(&self) -> Box<dyn Io> {
        Box::new(FsFile(self.0))
    }
}

fn open(mode: Mode, name: &std::ffi::CStr) -> ComResult<Option<Box<dyn Io>>> {
    let h = if mode == Mode::Record {
        FS_FOpenFileWrite(name)?
    } else {
        FS_FOpenFileRead(name, 1)?.1
    };
    if h != 0 && mode == Mode::Record {
        FS_ForceFlush(h)?; // a killed run keeps what it recorded
    }
    Ok((h != 0).then(|| Box::new(FsFile(h)) as Box<dyn Io>))
}

pub fn Com_InitJournaling() -> ComResult<()> {
    Com_StartupVariable(Some(c"journal"))?;
    com_journal.set(Some(Cvar_Get(c"journal", c"0", CVAR_INIT)?));
    let mode = match com_journal.get().integer() {
        1 => Mode::Record,
        2 => Mode::Replay,
        _ => return Ok(()),
    };
    if mode == Mode::Record {
        com_printf!(c!("Journaling events\n"));
    } else {
        com_printf!(c!("Replaying journaled events\n"));
    }
    let files = (open(mode, c"journal.dat")?, open(mode, c"journaldata.dat")?);
    if let (Some(events), Some(data)) = files {
        if journal::start(mode, events, data) {
            return Ok(());
        }
    }
    Cvar_Set(c"journal", c"0")?;
    com_printf!(c!("Couldn't open journal files\n"));
    Ok(())
}

/// Com_Shutdown: writes what is pending and closes the files
pub fn Com_ShutdownJournaling() {
    journal::finish();
}
