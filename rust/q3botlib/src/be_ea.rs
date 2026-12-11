//! be_ea.c: the elementary actions, the bot's input for a frame
//! (movement, view, buttons, and commands sent as client commands).
//!
//! Part of the GPL Quake III Arena source port, GPLv2 or later.

use std::ffi::{c_int, CStr};

use crate::shared::*;

const MAX_USERMOVE: f32 = 400.0;
/// The C's value, which is also ACTION_CROUCH's: a bot that crouched last
/// frame can't jump this one, as in 1.32.
const ACTION_JUMPEDLASTFRAME: c_int = 128;

/// be_ea.c's globals (`BotLibState::ea`): one input per client, built by EA_Setup.
pub struct EaState {
    pub botinputs: Vec<bot_input_t>,
}

impl EaState {
    pub const fn new() -> Self {
        EaState { botinputs: Vec::new() }
    }

    /// `client`'s input
    #[inline(always)]
    fn input(&mut self, client: c_int) -> &mut bot_input_t {
        &mut self.botinputs[client as usize]
    }
}

fn command(client: c_int, cmd: &CStr) {
    botimport().BotClientCommand(client, cmd);
}

// EA_Say, EA_SayTeam, EA_Command: no state (see be_interface's module doc)
pub(crate) fn EA_Say(client: c_int, str_: &CStr) {
    command(client, &va!(c"say %s", str_));
}

pub(crate) fn EA_SayTeam(client: c_int, str_: &CStr) {
    command(client, &va!(c"say_team %s", str_));
}

pub(crate) fn EA_Command(client: c_int, command_: &CStr) {
    command(client, command_);
}

pub(crate) fn EA_Action(client: c_int, action: c_int, ea: &mut EaState) {
    ea.input(client).actionflags |= action;
}

pub(crate) fn EA_Gesture(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_GESTURE, ea);
}

pub(crate) fn EA_Attack(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_ATTACK, ea);
}

pub(crate) fn EA_Talk(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_TALK, ea);
}

pub(crate) fn EA_Use(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_USE, ea);
}

pub(crate) fn EA_Respawn(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_RESPAWN, ea);
}

pub(crate) fn EA_Crouch(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_CROUCH, ea);
}

pub(crate) fn EA_Walk(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_WALK, ea);
}

pub(crate) fn EA_MoveUp(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_MOVEUP, ea);
}

pub(crate) fn EA_MoveDown(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_MOVEDOWN, ea);
}

pub(crate) fn EA_MoveForward(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_MOVEFORWARD, ea);
}

pub(crate) fn EA_MoveBack(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_MOVEBACK, ea);
}

pub(crate) fn EA_MoveLeft(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_MOVELEFT, ea);
}

pub(crate) fn EA_MoveRight(client: c_int, ea: &mut EaState) {
    EA_Action(client, ACTION_MOVERIGHT, ea);
}

pub(crate) fn EA_SelectWeapon(client: c_int, weapon: c_int, ea: &mut EaState) {
    ea.input(client).weapon = weapon;
}

/// Set `flag`, unless the bot jumped last frame: then clear it.
fn jump_flag(client: c_int, flag: c_int, ea: &mut EaState) {
    let bi = ea.input(client);
    if bi.actionflags & ACTION_JUMPEDLASTFRAME != 0 {
        bi.actionflags &= !flag;
    } else {
        bi.actionflags |= flag;
    }
}

pub(crate) fn EA_Jump(client: c_int, ea: &mut EaState) {
    jump_flag(client, ACTION_JUMP, ea);
}

pub(crate) fn EA_DelayedJump(client: c_int, ea: &mut EaState) {
    jump_flag(client, ACTION_DELAYEDJUMP, ea);
}

pub(crate) fn EA_Move(client: c_int, dir: &vec3_t, speed: f32, ea: &mut EaState) {
    let bi = ea.input(client);
    bi.dir = *dir;
    bi.speed = speed.clamp(-MAX_USERMOVE, MAX_USERMOVE);
}

pub(crate) fn EA_View(client: c_int, viewangles: &vec3_t, ea: &mut EaState) {
    ea.input(client).viewangles = *viewangles;
}

pub(crate) fn EA_EndRegular(_client: c_int, _thinktime: f32, _ea: &mut EaState) {}

pub(crate) fn EA_GetInput(client: c_int, thinktime: f32, out: &mut bot_input_t, ea: &mut EaState) {
    let bi = ea.input(client);
    bi.thinktime = thinktime;
    *out = *bi;
}

pub(crate) fn EA_ResetInput(client: c_int, ea: &mut EaState) {
    let bi = ea.input(client);
    let jumped = bi.actionflags & ACTION_JUMP != 0;
    *bi = bot_input_t {
        actionflags: if jumped { ACTION_JUMPEDLASTFRAME } else { 0 },
        viewangles: bi.viewangles,
        weapon: bi.weapon,
        ..Default::default()
    };
}

pub(crate) fn EA_Setup(ea: &mut EaState) -> c_int {
    let maxclients = botlibglobals.maxclients() as usize;
    ea.botinputs = vec![bot_input_t::default(); maxclients];
    BLERR_NOERROR
}

pub(crate) fn EA_Shutdown(ea: &mut EaState) {
    ea.botinputs = Vec::new();
}
