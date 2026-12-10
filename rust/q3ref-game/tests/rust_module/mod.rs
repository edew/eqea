//! The Rust game module (q3game, q3game-mp with feature test-api) as the
//! tests' `Module`: linked into the test, the functions and globals the
//! tests use by name taken by Rust path (`table!`), anything else found in
//! the test executable's symbol table (the crate's own symbols).
//!
//! The table is every name a test spells out (a string literal) that is a
//! `pub` function or global of q3game, plus the ones ai_dmq3_units builds
//! with format! (`{side}_altroutegoals`): regenerate it when a test starts
//! using another (a missing name panics: "no symbol").

use q3ref_game::Module;

macro_rules! table {
    ($k:ident) => {
        vec![
            ("AngleDifference", $k::game::ai_main::AngleDifference as *const () as usize),
            ("BG_AddPredictableEventToPlayerstate", $k::game::bg_misc::BG_AddPredictableEventToPlayerstate as *const () as usize),
            ("BG_CanItemBeGrabbed", $k::game::bg_misc::BG_CanItemBeGrabbed as *const () as usize),
            ("BG_EvaluateTrajectory", $k::game::bg_misc::BG_EvaluateTrajectory as *const () as usize),
            ("BG_EvaluateTrajectoryDelta", $k::game::bg_misc::BG_EvaluateTrajectoryDelta as *const () as usize),
            ("BG_FindItem", $k::game::bg_misc::BG_FindItem as *const () as usize),
            ("BG_FindItemForHoldable", $k::game::bg_misc::BG_FindItemForHoldable as *const () as usize),
            ("BG_FindItemForPowerup", $k::game::bg_misc::BG_FindItemForPowerup as *const () as usize),
            ("BG_FindItemForWeapon", $k::game::bg_misc::BG_FindItemForWeapon as *const () as usize),
            ("BG_PlayerStateToEntityState", $k::game::bg_misc::BG_PlayerStateToEntityState as *const () as usize),
            ("BG_PlayerStateToEntityStateExtraPolate", $k::game::bg_misc::BG_PlayerStateToEntityStateExtraPolate as *const () as usize),
            ("BG_PlayerTouchesItem", $k::game::bg_misc::BG_PlayerTouchesItem as *const () as usize),
            ("BG_TouchJumpPad", $k::game::bg_misc::BG_TouchJumpPad as *const () as usize),
            ("BotAddressedToBot", $k::game::ai_cmd::BotAddressedToBot as *const () as usize),
            ("BotChangeViewAngle", $k::game::ai_main::BotChangeViewAngle as *const () as usize),
            ("BotChangeViewAngles", $k::game::ai_main::BotChangeViewAngles as *const () as usize),
            ("BotChatTest", $k::game::ai_chat::BotChatTest as *const () as usize),
            ("BotChatTime", $k::game::ai_chat::BotChatTime as *const () as usize),
            ("BotChat_Death", $k::game::ai_chat::BotChat_Death as *const () as usize),
            ("BotChat_EndLevel", $k::game::ai_chat::BotChat_EndLevel as *const () as usize),
            ("BotChat_EnemySuicide", $k::game::ai_chat::BotChat_EnemySuicide as *const () as usize),
            ("BotChat_EnterGame", $k::game::ai_chat::BotChat_EnterGame as *const () as usize),
            ("BotChat_ExitGame", $k::game::ai_chat::BotChat_ExitGame as *const () as usize),
            ("BotChat_HitNoDeath", $k::game::ai_chat::BotChat_HitNoDeath as *const () as usize),
            ("BotChat_HitNoKill", $k::game::ai_chat::BotChat_HitNoKill as *const () as usize),
            ("BotChat_HitTalking", $k::game::ai_chat::BotChat_HitTalking as *const () as usize),
            ("BotChat_Kill", $k::game::ai_chat::BotChat_Kill as *const () as usize),
            ("BotChat_Random", $k::game::ai_chat::BotChat_Random as *const () as usize),
            ("BotChat_StartLevel", $k::game::ai_chat::BotChat_StartLevel as *const () as usize),
            ("BotCreateWayPoint", $k::game::ai_dmq3::BotCreateWayPoint as *const () as usize),
            ("BotFirstClientInRankings", $k::game::ai_chat::BotFirstClientInRankings as *const () as usize),
            ("BotGetMessageTeamGoal", $k::game::ai_cmd::BotGetMessageTeamGoal as *const () as usize),
            ("BotGetPatrolWaypoints", $k::game::ai_cmd::BotGetPatrolWaypoints as *const () as usize),
            ("BotGetTime", $k::game::ai_cmd::BotGetTime as *const () as usize),
            ("BotInitWaypoints", $k::game::ai_dmq3::BotInitWaypoints as *const () as usize),
            ("BotInputToUserCommand", $k::game::ai_main::BotInputToUserCommand as *const () as usize),
            ("BotIsFirstInRankings", $k::game::ai_chat::BotIsFirstInRankings as *const () as usize),
            ("BotIsLastInRankings", $k::game::ai_chat::BotIsLastInRankings as *const () as usize),
            ("BotLastClientInRankings", $k::game::ai_chat::BotLastClientInRankings as *const () as usize),
            ("BotMapTitle", $k::game::ai_chat::BotMapTitle as *const () as usize),
            ("BotNearestVisibleItem", $k::game::ai_cmd::BotNearestVisibleItem as *const () as usize),
            ("BotNumActivePlayers", $k::game::ai_chat::BotNumActivePlayers as *const () as usize),
            ("BotRandomOpponentName", $k::game::ai_chat::BotRandomOpponentName as *const () as usize),
            ("BotRandomWeaponName", $k::game::ai_chat::BotRandomWeaponName as *const () as usize),
            ("BotReadSessionData", $k::game::ai_main::BotReadSessionData as *const () as usize),
            ("BotSetInfoConfigString", $k::game::ai_main::BotSetInfoConfigString as *const () as usize),
            ("BotTeamLeader", $k::game::ai_main::BotTeamLeader as *const () as usize),
            ("BotUpdateInfoConfigStrings", $k::game::ai_main::BotUpdateInfoConfigStrings as *const () as usize),
            ("BotUpdateInput", $k::game::ai_main::BotUpdateInput as *const () as usize),
            ("BotValidChatPosition", $k::game::ai_chat::BotValidChatPosition as *const () as usize),
            ("BotVisibleEnemies", $k::game::ai_chat::BotVisibleEnemies as *const () as usize),
            ("BotWeaponNameForMeansOfDeath", $k::game::ai_chat::BotWeaponNameForMeansOfDeath as *const () as usize),
            ("BotWriteSessionData", $k::game::ai_main::BotWriteSessionData as *const () as usize),
            ("ConcatArgs", $k::game::g_cmds::ConcatArgs as *const () as usize),
            ("FindClientByName", $k::game::ai_cmd::FindClientByName as *const () as usize),
            ("FindEnemyByName", $k::game::ai_cmd::FindEnemyByName as *const () as usize),
            ("G_Alloc", $k::game::g_mem::G_Alloc as *const () as usize),
            ("G_FilterPacket", $k::game::g_svcmds::G_FilterPacket as *const () as usize),
            ("G_FindConfigstringIndex", $k::game::g_utils::G_FindConfigstringIndex as *const () as usize),
            ("G_GetArenaInfoByMap", $k::game::g_bot::G_GetArenaInfoByMap as *const () as usize),
            ("G_GetBotInfoByName", $k::game::g_bot::G_GetBotInfoByName as *const () as usize),
            ("G_InitBots", $k::game::g_bot::G_InitBots as *const () as usize),
            ("G_InitMemory", $k::game::g_mem::G_InitMemory as *const () as usize),
            ("G_ModelIndex", $k::game::g_utils::G_ModelIndex as *const () as usize),
            ("G_NewString", $k::game::g_spawn::G_NewString as *const () as usize),
            ("G_ParseField", $k::game::g_spawn::G_ParseField as *const () as usize),
            ("G_ParseInfos", $k::game::g_bot::G_ParseInfos as *const () as usize),
            ("G_ProcessIPBans", $k::game::g_svcmds::G_ProcessIPBans as *const () as usize),
            ("G_SetMovedir", $k::game::g_utils::G_SetMovedir as *const () as usize),
            ("G_SoundIndex", $k::game::g_utils::G_SoundIndex as *const () as usize),
            ("NumPlayersOnSameTeam", $k::game::ai_cmd::NumPlayersOnSameTeam as *const () as usize),
            ("OtherTeam", $k::game::g_team::OtherTeam as *const () as usize),
            ("PM_UpdateViewAngles", $k::game::bg_pmove::PM_UpdateViewAngles as *const () as usize),
            ("Pmove", $k::game::bg_pmove::Pmove as *const () as usize),
            ("PmoveSingle", $k::game::bg_pmove::PmoveSingle as *const () as usize),
            ("RemoveColorEscapeSequences", $k::game::ai_main::RemoveColorEscapeSequences as *const () as usize),
            ("SanitizeString", $k::game::g_cmds::SanitizeString as *const () as usize),
            ("Svcmd_AddIP_f", $k::game::g_svcmds::Svcmd_AddIP_f as *const () as usize),
            ("Svcmd_BotList_f", $k::game::g_bot::Svcmd_BotList_f as *const () as usize),
            ("Svcmd_GameMem_f", $k::game::g_mem::Svcmd_GameMem_f as *const () as usize),
            ("Svcmd_RemoveIP_f", $k::game::g_svcmds::Svcmd_RemoveIP_f as *const () as usize),
            ("TeamName", $k::game::g_team::TeamName as *const () as usize),
            ("Team_InitGame", $k::game::g_team::Team_InitGame as *const () as usize),
            ("Team_SetFlagStatus", $k::game::g_team::Team_SetFlagStatus as *const () as usize),
            ("dllEntry", q3testkit::c_dll_entry!($k::game::g_syscalls::dllEntry) as *const () as usize),
            ("random", $k::game::q_shared_h::random as *const () as usize),
            ("vectoyaw", $k::game::g_utils::vectoyaw as *const () as usize),
            ("vmMain", $k::game::g_main::vmMain as *const () as usize),
            ("vtos", $k::game::g_utils::vtos as *const () as usize),
            ("bg_itemlist", &raw const $k::game::bg_misc::bg_itemlist as usize),
            ("bg_numItems", &raw const $k::game::bg_misc::bg_numItems as usize),
            ("blue_altroutegoals", &raw const $k::game::ai_dmq3::blue_altroutegoals as usize),
            ("blue_numaltroutegoals", &raw const $k::game::ai_dmq3::blue_numaltroutegoals as usize),
            ("bot_challenge", &raw const $k::game::ai_dmq3::bot_challenge as usize),
            ("bot_developer", &raw const $k::game::ai_main::bot_developer as usize),
            ("bot_fastchat", &raw const $k::game::ai_dmq3::bot_fastchat as usize),
            ("bot_interbreedbots", &raw const $k::game::ai_main::bot_interbreedbots as usize),
            ("bot_interbreedchar", &raw const $k::game::ai_main::bot_interbreedchar as usize),
            ("bot_interbreedcycle", &raw const $k::game::ai_main::bot_interbreedcycle as usize),
            ("bot_interbreedwrite", &raw const $k::game::ai_main::bot_interbreedwrite as usize),
            ("bot_nochat", &raw const $k::game::ai_dmq3::bot_nochat as usize),
            ("bot_report", &raw const $k::game::ai_main::bot_report as usize),
            ("bot_testrchat", &raw const $k::game::ai_dmq3::bot_testrchat as usize),
            ("bot_testsolid", &raw const $k::game::ai_main::bot_testsolid as usize),
            ("botstates", &raw const $k::game::ai_main::botstates as usize),
            ("c_pmove", &raw const $k::game::bg_pmove::c_pmove as usize),
            ("ctf_blueflag", &raw const $k::game::ai_dmq3::ctf_blueflag as usize),
            ("ctf_redflag", &raw const $k::game::ai_dmq3::ctf_redflag as usize),
            ("floattime", &raw const $k::game::ai_main::floattime as usize),
            ("g_clients", &raw const $k::game::g_main::g_clients as usize),
            ("g_entities", &raw const $k::game::g_main::g_entities as usize),
            ("g_numArenas", &raw const $k::game::g_bot::g_numArenas as usize),
            ("g_spSkill", &raw const $k::game::ai_dmq3::g_spSkill as usize),
            ("gametype", &raw const $k::game::ai_dmq3::gametype as usize),
            ("level", unsafe { &raw const (*$k::game::g_main::GAME.as_ptr()).level } as usize),
            ("maxclients", &raw const $k::game::ai_dmq3::maxclients as usize),
            ("notleader", &raw const $k::game::ai_cmd::notleader as usize),
            ("pm_accelerate", &raw const $k::game::bg_pmove::pm_accelerate as usize),
            ("pm_airaccelerate", &raw const $k::game::bg_pmove::pm_airaccelerate as usize),
            ("pm_duckScale", &raw const $k::game::bg_pmove::pm_duckScale as usize),
            ("pm_flightfriction", &raw const $k::game::bg_pmove::pm_flightfriction as usize),
            ("pm_flyaccelerate", &raw const $k::game::bg_pmove::pm_flyaccelerate as usize),
            ("pm_friction", &raw const $k::game::bg_pmove::pm_friction as usize),
            ("pm_spectatorfriction", &raw const $k::game::bg_pmove::pm_spectatorfriction as usize),
            ("pm_stopspeed", &raw const $k::game::bg_pmove::pm_stopspeed as usize),
            ("pm_swimScale", &raw const $k::game::bg_pmove::pm_swimScale as usize),
            ("pm_wateraccelerate", &raw const $k::game::bg_pmove::pm_wateraccelerate as usize),
            ("pm_waterfriction", &raw const $k::game::bg_pmove::pm_waterfriction as usize),
            ("pml", &raw const $k::game::bg_pmove::pml as usize),
            ("podium1", &raw const $k::game::g_arenas::podium1 as usize),
            ("podium2", &raw const $k::game::g_arenas::podium2 as usize),
            ("podium3", &raw const $k::game::g_arenas::podium3 as usize),
            ("red_altroutegoals", &raw const $k::game::ai_dmq3::red_altroutegoals as usize),
            ("red_numaltroutegoals", &raw const $k::game::ai_dmq3::red_numaltroutegoals as usize),
            ("teamgame", &raw const $k::game::g_team::teamgame as usize),
        ]
    };
}

/// MISSIONPACK's only.
macro_rules! table_mp {
    ($k:ident) => {
        vec![
            ("blueobelisk", &raw const $k::game::ai_dmq3::blueobelisk as usize),
            ("ctf_neutralflag", &raw const $k::game::ai_dmq3::ctf_neutralflag as usize),
            ("neutralobelisk", &raw const $k::game::ai_dmq3::neutralobelisk as usize),
            ("redobelisk", &raw const $k::game::ai_dmq3::redobelisk as usize),
        ]
    };
}

/// q3game (baseq3) or q3game-mp (missionpack).
pub fn module(mp: bool) -> Module {
    if mp {
        let mut t: Vec<(&'static str, usize)> = table!(q3game_mp);
        t.extend::<Vec<(&'static str, usize)>>(table_mp!(q3game_mp));
        Module::rust("q3game_mp", t)
    } else {
        Module::rust("q3game", table!(q3game))
    }
}
