//! NetLogo itself: finding an install and starting the run bridge (`engine`), the "Get NetLogo"
//! download (`netlogo_get`), NetLogo's extensions panel (`nlext`), the names NetLogo knows for
//! highlighting (`language`), and reopening a model on NetLogo when the native engine cannot go
//! on (`fallback`).

pub(crate) mod engine;
pub(crate) mod fallback;
pub(crate) mod language;
pub(crate) mod netlogo_get;
pub(crate) mod nlext;
