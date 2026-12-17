//! Everything about the original Mac game: its file formats and the tests
//! of the port against recordings of the original's code
//! (`re/tools/emu_*.py`, run in Unicorn; see `tests/`).

pub mod bytes;
pub mod cicn;
pub mod graphics;
pub mod hlvl;
pub mod hrsp;
pub mod masks;
pub mod pef;
pub mod qtma;
pub mod pict;
pub mod resfork;
pub mod snd;
pub mod text;
pub mod words;
pub mod world;
