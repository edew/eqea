//! the types and constants of `server/server.h` (under code/).
//! Generated once from id's header by bindgen; edited by hand since.

use crate::*;

pub const PERS_SCORE: i32 = 0;
pub const MAX_ENT_CLUSTERS: i32 = 16;
pub const MAX_CHALLENGES: i32 = 1024;
pub const AUTHORIZE_TIMEOUT: i32 = 5000;
pub const MAX_MASTER_SERVERS: i32 = 5;
pub const SS_DEAD: serverState_t = 0;
pub const SS_LOADING: serverState_t = 1;
pub const SS_GAME: serverState_t = 2;
pub type serverState_t = ::core::ffi::c_uint;
q3zero::zeroable! {
#[repr(C)]
#[derive(Debug, Default, Copy, Clone)]
pub struct clientSnapshot_t {
    pub areabytes: ::core::ffi::c_int,
    pub areabits: [byte; 32usize],
    pub ps: playerState_t,
    pub num_entities: ::core::ffi::c_int,
    pub first_entity: ::core::ffi::c_int,
    pub messageSent: ::core::ffi::c_int,
    pub messageAcked: ::core::ffi::c_int,
    pub messageSize: ::core::ffi::c_int,
}
}
pub const CS_FREE: clientState_t = 0;
pub const CS_ZOMBIE: clientState_t = 1;
pub const CS_CONNECTED: clientState_t = 2;
pub const CS_PRIMED: clientState_t = 3;
pub const CS_ACTIVE: clientState_t = 4;
pub type clientState_t = ::core::ffi::c_uint;
crate::zeroed_default! {
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct challenge_t {
    pub adr: netadr_t,
    pub challenge: ::core::ffi::c_int,
    pub time: ::core::ffi::c_int,
    pub pingTime: ::core::ffi::c_int,
    pub firstTime: ::core::ffi::c_int,
    pub connected: bool,
}
}
