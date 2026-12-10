//! be_ea.c: the elementary actions, the bot's input for a frame
//! (movement, view, buttons, and commands sent as client commands).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_char, c_int};

use crate::shared::*;

const MAX_USERMOVE: f32 = 400.0;
/// The C's value, which is also ACTION_CROUCH's: a bot that crouched last
/// frame can't jump this one, as in 1.32.
const ACTION_JUMPEDLASTFRAME: c_int = 128;

/// be_ea.c's globals: one input per client, built by EA_Setup.
pub struct EaState {
    pub botinputs: Vec<bot_input_t>,
}

pub static EASTATE: q3shared::global::Global<EaState> =
    q3shared::global::Global::new(EaState { botinputs: Vec::new() });

/// `client`'s input. Every be_ea.c function is an entry point that takes
/// this one short borrow and calls nothing that comes back in.
#[inline(always)]
fn input(client: c_int) -> &'static mut bot_input_t {
    // SAFETY: see above; the engine's thread only
    let eastate = unsafe { EASTATE.get() };
    &mut eastate.botinputs[client as usize]
}

unsafe fn command(client: c_int, cmd: *mut c_char) {
    botimport().BotClientCommand(client, cmd);
}

pub(crate) unsafe fn EA_Say(client: c_int, str_: *mut c_char) {
    command(client, va!(c"say %s".as_ptr(), str_));
}

pub(crate) unsafe fn EA_SayTeam(client: c_int, str_: *mut c_char) {
    command(client, va!(c"say_team %s".as_ptr(), str_));
}

pub(crate) unsafe fn EA_Command(client: c_int, command_: *mut c_char) {
    command(client, command_);
}

pub(crate) fn EA_Action(client: c_int, action: c_int) {
    input(client).actionflags |= action;
}

pub(crate) fn EA_Gesture(client: c_int) {
    EA_Action(client, ACTION_GESTURE);
}

pub(crate) fn EA_Attack(client: c_int) {
    EA_Action(client, ACTION_ATTACK);
}

pub(crate) fn EA_Talk(client: c_int) {
    EA_Action(client, ACTION_TALK);
}

pub(crate) fn EA_Use(client: c_int) {
    EA_Action(client, ACTION_USE);
}

pub(crate) fn EA_Respawn(client: c_int) {
    EA_Action(client, ACTION_RESPAWN);
}

pub(crate) fn EA_Crouch(client: c_int) {
    EA_Action(client, ACTION_CROUCH);
}

pub(crate) fn EA_Walk(client: c_int) {
    EA_Action(client, ACTION_WALK);
}

pub(crate) fn EA_MoveUp(client: c_int) {
    EA_Action(client, ACTION_MOVEUP);
}

pub(crate) fn EA_MoveDown(client: c_int) {
    EA_Action(client, ACTION_MOVEDOWN);
}

pub(crate) fn EA_MoveForward(client: c_int) {
    EA_Action(client, ACTION_MOVEFORWARD);
}

pub(crate) fn EA_MoveBack(client: c_int) {
    EA_Action(client, ACTION_MOVEBACK);
}

pub(crate) fn EA_MoveLeft(client: c_int) {
    EA_Action(client, ACTION_MOVELEFT);
}

pub(crate) fn EA_MoveRight(client: c_int) {
    EA_Action(client, ACTION_MOVERIGHT);
}

pub(crate) fn EA_SelectWeapon(client: c_int, weapon: c_int) {
    input(client).weapon = weapon;
}

/// Set `flag`, unless the bot jumped last frame: then clear it.
fn jump_flag(client: c_int, flag: c_int) {
    let bi = input(client);
    if bi.actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        bi.actionflags &= !flag;
    } else {
        bi.actionflags |= flag;
    }
}

pub(crate) fn EA_Jump(client: c_int) {
    jump_flag(client, ACTION_JUMP);
}

pub(crate) fn EA_DelayedJump(client: c_int) {
    jump_flag(client, ACTION_DELAYEDJUMP);
}

pub(crate) unsafe fn EA_Move(client: c_int, dir: *mut f32, speed: f32) {
    let bi = input(client);
    bi.dir = *(dir as *const [f32; 3]);
    bi.speed = speed.clamp(-MAX_USERMOVE, MAX_USERMOVE);
}

pub(crate) unsafe fn EA_View(client: c_int, viewangles: *mut f32) {
    input(client).viewangles = *(viewangles as *const [f32; 3]);
}

pub(crate) fn EA_EndRegular(_client: c_int, _thinktime: f32) {}

pub(crate) unsafe fn EA_GetInput(client: c_int, thinktime: f32, out: *mut bot_input_t) {
    let bi = input(client);
    bi.thinktime = thinktime;
    *out = *bi;
}

pub(crate) fn EA_ResetInput(client: c_int) {
    let bi = input(client);
    let jumped = bi.actionflags & ACTION_JUMP != 0;
    *bi = bot_input_t {
        actionflags: if jumped { ACTION_JUMPEDLASTFRAME } else { 0 },
        viewangles: bi.viewangles,
        weapon: bi.weapon,
        ..Default::default()
    };
}

pub(crate) fn EA_Setup() -> c_int {
    let maxclients = botlibglobals.maxclients() as usize;
    // SAFETY: an entry point (BotLibSetup)
    unsafe { EASTATE.get() }.botinputs = vec![bot_input_t::default(); maxclients];
    BLERR_NOERROR
}

pub(crate) fn EA_Shutdown() {
    // SAFETY: an entry point (BotLibShutdown)
    unsafe { EASTATE.get() }.botinputs = Vec::new();
}
