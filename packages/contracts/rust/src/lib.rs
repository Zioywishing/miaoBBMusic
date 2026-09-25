#![forbid(unsafe_code)]

pub mod generated {
    include!(concat!(env!("OUT_DIR"), "/miaobb.v1.rs"));
}

pub mod playback {
    include!(concat!(env!("OUT_DIR"), "/miaobb.v2.rs"));
}
