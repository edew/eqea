// The rare-path bot cases (the test `lockstep_bot_paths`): a fixed map,
// gametype, set of bots and scripted players each, aimed at the parts of
// the bot AI the random bot cases seldom reach:
// - activate goals: maps whose routes go through doors opened by a button
//   (pressed or shot) or a trigger: BotGetActivateGoal, BotFuncButton- /
//   BotFuncDoorActivateGoal, the activate-goal stack and the
//   Seek_ActivateEntity node (q3dm7, in both games: missionpack runs over
//   baseq3's paks; the shootable buttons of q3dm11 and q3tourney6 and the
//   buttons of mpteam8 and mpterra2 are not on the bots' routes there);
// - chat: bot_fastchat (every BotChat_* fires when its moment comes),
//   bot_testichat (BotChatTest at setup), bot_testrchat, and players who
//   say things the bots' reply chats match (BotCheckConsoleMessages'
//   BotReplyChat), kill themselves (BotChat_EnemySuicide);
// - team orders: players who give the bots every order of match.c in team
//   chat (ai_cmd.c's BotMatch_*), take or hand over the leadership, ask
//   them what they do, set checkpoints, patrols, formations; teams of 2,
//   3 and more for the branches of BotTeamOrders / BotCTFOrders /
//   Bot1FCTFOrders / BotObeliskOrders / BotHarvesterOrders (ai_team.c;
//   their CTFS_AGRESSIVE halves need 240 s of CTF or one flag CTF:
//   LOCKSTEP_PATH_FRAMES=6000, and are dead in overload and harvester,
//   where nothing sets the strategy);
// - voice commands (missionpack: vsay_team, vtell, ai_vcmd.c);
// - an admin who moves bots to the spectators and back (the observer
//   node), bot_report, bot_challenge, bot_interbreedchar, and the crusher
//   script of (mp)q3tourney6 (BotMapScripts).

use super::*;

/// What the scripted players of a path case do besides playing.
pub const TALK_CHAT: u32 = 1;
pub const TALK_ORDERS: u32 = 2;
pub const TALK_VOICE: u32 = 4;
pub const TALK_ADMIN: u32 = 8;

pub struct PathCase {
    pub name: &'static str,
    pub mp: bool,
    pub map: &'static str,
    pub gametype: i32,
    /// "name skill [team]", as addbot takes them
    pub bots: &'static [&'static str],
    /// the scripted players' teams ("" in the free-for-all games)
    pub players: &'static [&'static str],
    pub talk: u32,
    /// more cvars (set on the command line, after the case's own)
    pub cvars: &'static [(&'static str, &'static str)],
    pub frames: u32,
}

pub const PATH_CASES: &[PathCase] = &[
    // --- chat
    PathCase {
        name: "chat-ffa",
        mp: false,
        map: "q3dm17",
        gametype: 0,
        bots: &["sarge 3", "doom 4", "ranger 2", "visor 5"],
        players: &["", ""],
        talk: TALK_CHAT | TALK_ADMIN,
        cvars: &[("bot_fastchat", "1"), ("fraglimit", "15")],
        frames: 2500,
    },
    PathCase {
        name: "chat-test",
        mp: false,
        map: "q3dm6",
        gametype: 0,
        bots: &["anarki 3", "xaero 4"],
        players: &[""],
        talk: TALK_CHAT,
        cvars: &[("bot_testichat", "1"), ("bot_testrchat", "1")],
        frames: 600,
    },
    PathCase {
        name: "chat-tourney",
        mp: false,
        map: "q3tourney6",
        gametype: 1,
        bots: &["hunter 4", "mynx 4", "orbb 2"],
        players: &[],
        talk: 0,
        cvars: &[("bot_fastchat", "1"), ("fraglimit", "2"), ("bot_challenge", "1")],
        frames: 2000,
    },
    // bot_interbreedchar: the bots of a tournament replaced by interbred
    // ones, bred again at each match's end
    PathCase {
        name: "interbreed",
        mp: false,
        map: "q3tourney2",
        gametype: 1,
        bots: &["sarge 4", "doom 4"],
        players: &[],
        talk: 0,
        cvars: &[
            ("fraglimit", "1"),
            ("bot_interbreedchar", "sarge"),
            ("bot_interbreedbots", "3"),
            ("bot_interbreedcycle", "1"),
            ("bot_interbreedwrite", "interbred"),
        ],
        frames: 2000,
    },
    // --- activate goals (buttons, shootable buttons, doors)
    PathCase {
        name: "activate-q3dm7",
        mp: false,
        map: "q3dm7",
        gametype: 0,
        bots: &["klesk 4", "bitterman 3", "keel 5", "major 2"],
        players: &[""],
        talk: 0,
        cvars: &[],
        frames: 2500,
    },
    // --- team orders
    PathCase {
        name: "orders-tdm",
        mp: false,
        map: "q3dm7",
        gametype: 3,
        bots: &["sarge 4 red", "doom 3 red", "ranger 4 red", "visor 3 blue", "major 4 blue", "keel 2 blue", "klesk 3 blue"],
        players: &["red", "blue"],
        talk: TALK_ORDERS | TALK_ADMIN,
        cvars: &[("bot_report", "1")],
        frames: 2500,
    },
    PathCase {
        name: "orders-ctf",
        mp: false,
        map: "q3ctf1",
        gametype: 4,
        bots: &["sarge 4 red", "doom 3 red", "visor 3 blue"],
        players: &["red", "blue"],
        talk: TALK_ORDERS,
        cvars: &[("capturelimit", "0")],
        frames: 3000,
    },
    PathCase {
        name: "ctf-big",
        mp: false,
        map: "q3ctf4",
        gametype: 4,
        bots: &[
            "sarge 5 red", "doom 5 red", "ranger 4 red", "anarki 4 red", "hunter 5 red",
            "visor 5 blue", "major 4 blue", "keel 5 blue", "xaero 5 blue", "mynx 4 blue",
        ],
        players: &[],
        talk: 0,
        cvars: &[("capturelimit", "0")],
        frames: 2500,
    },
    // --- missionpack: chat, voice commands, one-flag CTF, overload,
    // harvester, activate goals
    PathCase {
        name: "mp-chat-ffa",
        mp: true,
        map: "mpq3tourney6",
        gametype: 0,
        bots: &["james 3", "janet 4", "sarge 2", "doom 5"],
        players: &["", ""],
        talk: TALK_CHAT | TALK_ADMIN,
        cvars: &[("bot_fastchat", "1"), ("fraglimit", "4"), ("bot_challenge", "1")],
        frames: 2500,
    },
    PathCase {
        name: "mp-chat-test",
        mp: true,
        map: "mptourney1",
        gametype: 0,
        bots: &["janet 3", "major 4"],
        players: &[""],
        talk: TALK_CHAT,
        cvars: &[("bot_testichat", "1"), ("bot_testrchat", "1"), ("bot_testsolid", "1")],
        frames: 500,
    },
    PathCase {
        name: "activate-mp-q3dm7",
        mp: true,
        map: "q3dm7",
        gametype: 0,
        bots: &["james 4", "janet 4", "sarge 5", "doom 4"],
        players: &[],
        talk: 0,
        cvars: &[],
        frames: 2500,
    },
    PathCase {
        name: "voice-ctf",
        mp: true,
        map: "mpq3ctf1",
        gametype: 4,
        bots: &["james 4 red", "janet 3 red", "sarge 4 red", "doom 4 blue", "major 3 blue"],
        players: &["red"],
        talk: TALK_VOICE | TALK_ORDERS,
        cvars: &[("capturelimit", "0")],
        frames: 3000,
    },
    PathCase {
        name: "voice-tdm",
        mp: true,
        map: "mpteam6",
        gametype: 3,
        bots: &["james 4 red", "janet 3 red", "sarge 4 blue", "doom 4 blue", "major 3 blue", "visor 3 blue"],
        players: &["red"],
        talk: TALK_VOICE | TALK_ORDERS | TALK_ADMIN,
        cvars: &[("bot_report", "1")],
        frames: 2000,
    },
    PathCase {
        name: "voice-1fctf",
        mp: true,
        map: "mpteam3",
        gametype: 6,
        bots: &["james 4 red", "janet 3 red", "sarge 4 red", "doom 4 blue", "major 3 blue"],
        players: &["red", "blue"],
        talk: TALK_VOICE | TALK_ORDERS,
        cvars: &[("capturelimit", "0")],
        frames: 3000,
    },
    PathCase {
        name: "orders-1fctf",
        mp: true,
        map: "mpteam1",
        gametype: 6,
        bots: &["james 4 red", "doom 4 blue", "major 3 blue"],
        players: &["red"],
        talk: TALK_VOICE | TALK_ORDERS,
        cvars: &[("capturelimit", "0")],
        frames: 3000,
    },
    PathCase {
        name: "orders-obelisk",
        mp: true,
        map: "mpteam3",
        gametype: 5,
        bots: &["james 4 red", "janet 3 red", "doom 4 blue", "major 3 blue", "visor 4 blue", "keel 4 blue"],
        players: &["blue"],
        talk: TALK_VOICE | TALK_ORDERS | TALK_ADMIN,
        cvars: &[("capturelimit", "0"), ("g_obeliskHealth", "200")],
        frames: 3000,
    },
    PathCase {
        name: "orders-harvester",
        mp: true,
        map: "mpteam6",
        gametype: 7,
        bots: &["james 4 red", "janet 3 red", "doom 4 blue", "major 3 blue"],
        players: &["red"],
        talk: TALK_VOICE | TALK_ORDERS,
        cvars: &[("capturelimit", "0")],
        frames: 3000,
    },
    PathCase {
        name: "obelisk-mpteam8",
        mp: true,
        map: "mpteam8",
        gametype: 5,
        bots: &["james 4 red", "janet 4 red", "sarge 5 red", "doom 4 blue", "major 5 blue", "visor 4 blue"],
        players: &[],
        talk: 0,
        cvars: &[("capturelimit", "0")],
        frames: 2000,
    },
    PathCase {
        name: "harvester-mpterra2",
        mp: true,
        map: "mpterra2",
        gametype: 7,
        bots: &["james 4 red", "janet 4 red", "sarge 5 red", "doom 4 blue", "major 5 blue", "visor 4 blue"],
        players: &["red"],
        talk: TALK_ORDERS,
        cvars: &[("capturelimit", "0")],
        frames: 2000,
    },
];

/// The scripted players' names (MSG_* matches find them by name).
pub const PLAYER_NAMES: &[&str] = &["Commander", "Lieutenant", "Private"];

/// A path case's player's userinfo: its fixed name and team.
pub fn path_userinfo(r: &mut Rng, mp: bool, k: usize, team: &str) -> String {
    let model = *r.pick(&["sarge", "visor", "doom/red", "keel/blue"]);
    let mut s = format!("\\name\\{}\\model\\{model}\\headmodel\\{model}", PLAYER_NAMES[k % PLAYER_NAMES.len()]);
    if mp {
        s.push_str("\\team_model\\james\\team_headmodel\\*james");
    }
    s.push_str("\\handicap\\100");
    if !team.is_empty() {
        s.push_str(&format!("\\team\\{team}"));
    }
    s.push_str("\\color1\\4\\color2\\5\\sex\\male\\snaps\\20\\rate\\25000\\cl_anonymous\\0\\teamtask\\0\\teamoverlay\\1\\cg_predictItems\\1");
    s
}

/// (name, team) of client i from its CS_PLAYERS configstring.
pub fn player_info(h: &Host, i: usize) -> Option<(String, i32)> {
    const CS_PLAYERS: usize = 544;
    let cs = h.configstrings.get(CS_PLAYERS + i)?;
    if cs.is_empty() {
        return None;
    }
    let s = String::from_utf8_lossy(cs).into_owned();
    let parts: Vec<&str> = s.split('\\').collect();
    let mut name = None;
    let mut team = 0;
    for kv in parts.chunks(2) {
        if kv.len() == 2 {
            match kv[0] {
                "n" => name = Some(kv[1].to_string()),
                "t" => team = kv[1].parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    name.map(|n| (n, team))
}

/// botfiles/items.c's names (what the bots' goals are called), some the
/// synonyms of syn.c stand for, and some no map has
const ITEMS: &[&str] = &[
    "Heavy Armor", "Armor", "Mega Health", "Quad Damage", "Rocket Launcher", "Railgun", "Lightning Gun", "Plasma Gun",
    "Shotgun", "Grenade Launcher", "Red Flag", "Blue Flag", "Neutral Flag", "Red Obelisk", "Blue Obelisk", "Rockets",
    "50 Health", "Regeneration", "Personal Teleporter", "Kamikaze", "Invulnerability", "Nailgun", "Chaingun",
    "nothing at all", "quad", "ra", "rl",
];

const ORDERS: &[&str] = &[
    "{b} help me", "{b} help me near the {i}", "help {m}", "{b} meet {b2} at the {i}",
    "{b} accompany me", "{b} follow me for 2 minutes", "{b} go with {b2} near the {i}", "follow me", "cover {b} for 30 seconds",
    "{b} get the {i}", "go get the {i}", "{b} defend the {i}", "{b} guard the {i} for 1 minute", "defend the {i}",
    "{b} camp here", "{b} camp there for 30 seconds", "{b} camp over there", "{b} camp near the {i}", "{b} go to the {i}",
    "{b} camp here for ever",
    "{b} patrol from the {i} to the {i2} and back", "patrol from the {i} to the {i2} and reverse",
    "{b} patrol the {i} for 1 minute", "{b} patrol from the {i} to the {i2} to the {i3}",
    "{b} go get the flag", "get the enemy flag", "{b} capture the flag", "{b} attack the base", "kill the flag carrier",
    "{b} kill the flag carrier", "{b} kill {e}", "hunt down {e}", "{b} hunt down {e}",
    "{b} rush base", "{b} rush to the base", "{b} return the flag", "{b} return our flag",
    "who is the leader?", "is there a leader", "I am the leader", "{b} you are the leader", "{b} is the leader",
    "{b} wants to be the leader", "{b} is not the leader", "I quit being the leader", "I will not be the leader",
    "{b} stops being the leader",
    "{b} wait for me", "{b} wait for me at the {i}", "{b} wait for {b2} near the {i}", "{b} what are you doing?",
    "{b} report", "what is my command?", "{b} what should I do", "{b} where are you?", "where is {b}",
    "{b} create team alpha", "{b} join squad alpha", "{b} you are in team alpha", "{b} leave your team",
    "{b} ungroup", "{b} which team are you in?", "{b} what is your squad",
    "{b} dismissed", "{b} roam", "{b} cancel order", "everyone dismissed",
    "checkpoint home is at {pos}", "{b} checkpoint base is at gps {pos}", "checkpoint nowhere is at 99999 99999 99999",
    "{b} defend checkpoint home", "{b} camp at checkpoint base", "{b} patrol from checkpoint home to checkpoint base and loop",
    "{b} the formation intervening space is 3 meter", "{b} the formation intervening space is 10 feet",
    "{b} create a new wedge formation", "{b} form the wedge formation", "{b} your formation position is 1 relative to {b2}",
    "lead the way", "{b} lead the way", "lead the way {b}", "{b} lead {b2} the way",
    "{b} and {b2} get the flag", "everyone defend the {i}", "{b}, {b2} and {b3} attack the base", "everybody help me",
    "{e} get the {i}", "{b} blah blah", "{m} help me",
];

const MP_ORDERS: &[&str] = &[
    "{b} attack the obelisk", "{b} assault the enemy base", "{b} harvest", "{b} go harvesting", "{b} collect skulls",
    "suicide", "{b} die", "{b} suicide", "I want to defend", "I want to defend the Red Obelisk", "I want to be on offense",
    "I want to roam", "I will harvest", "I am on defense", "I do not want to defend", "I will attack the Blue Obelisk",
    "I want to capture the Red Flag", "I do not want to harvest",
];

const VOICE: &[&str] = &[
    "getflag", "offense", "defend", "defendflag", "patrol", "camp", "followme", "followflagcarrier", "returnflag",
    "startleader", "stopleader", "whoisleader", "wantondefense", "wantonoffense", "taunt", "nosuchvoice",
];

const CHAT: &[&str] = &[
    "hello {b}", "that is so weird", "it hurts", "what an accident", "you suck {b}", "I am the best", "gg", "nice shot",
    "{b} where did you learn to play", "lol", "camping again?", "what weapon is that", "I love the railgun", "die!",
    "{b} you are a bot", "where are you from", "hi", "bye",
];

/// A thing a scripted player says or does: (client command, or None for a
/// console command, the text).
pub fn path_talk(r: &mut Rng, h: &Host, maxc: usize, me: usize, talk: u32, mp: bool, origin: [f32; 3]) -> (bool, String) {
    let my = player_info(h, me);
    let my_team = my.as_ref().map_or(0, |x| x.1);
    let my_name = my.map_or("me".to_string(), |x| x.0);
    let mut mates = Vec::new();
    let mut enemies = Vec::new();
    let mut bot_nums = Vec::new();
    for i in 0..maxc {
        if i == me || h.clients[i].state != CState::Active {
            continue;
        }
        if let Some((n, t)) = player_info(h, i) {
            if h.clients[i].bot {
                bot_nums.push((i, t));
            }
            if t == my_team && my_team != 0 {
                mates.push(n);
            } else {
                enemies.push(n);
            }
        }
    }
    let all: Vec<String> = mates.iter().chain(enemies.iter()).cloned().collect();
    let pick_name = |r: &mut Rng, v: &Vec<String>| if v.is_empty() || r.chance(0.05) { "Nobody".to_string() } else { r.pick(v).clone() };
    let mut kinds = Vec::new();
    if talk & TALK_CHAT != 0 {
        kinds.push(0);
    }
    if talk & TALK_ORDERS != 0 {
        kinds.extend([1, 1, 1]);
    }
    if talk & TALK_VOICE != 0 && mp {
        kinds.extend([2, 2]);
    }
    if talk & TALK_ADMIN != 0 {
        kinds.push(3);
    }
    let fill = |r: &mut Rng, t: &str| -> String {
        let b = if r.chance(0.85) { pick_name(r, &mates) } else { pick_name(r, &all) };
        t.replace("{b}", &b)
            .replace("{b2}", &pick_name(r, &mates))
            .replace("{b3}", &pick_name(r, &mates))
            .replace("{e}", &pick_name(r, &enemies))
            .replace("{m}", &my_name)
            .replace("{i}", r.pick(ITEMS))
            .replace("{i2}", r.pick(ITEMS))
            .replace("{i3}", r.pick(ITEMS))
            .replace("{pos}", &format!("{} {} {}", origin[0] as i32, origin[1] as i32, origin[2] as i32))
    };
    match *r.pick(&kinds) {
        0 => {
            let t = *r.pick(CHAT);
            let t = fill(r, t);
            (true, format!("say {t}"))
        }
        1 => {
            let t = if mp && r.chance(0.3) { *r.pick(MP_ORDERS) } else { *r.pick(ORDERS) };
            let t = fill(r, t);
            // mostly team chat; now and then a tell to a bot or to everyone
            if r.chance(0.1) && !bot_nums.is_empty() {
                (true, format!("tell {} {t}", r.pick(&bot_nums).0))
            } else if r.chance(0.05) {
                (true, format!("say {t}"))
            } else {
                (true, format!("say_team {t}"))
            }
        }
        2 => {
            let v = *r.pick(VOICE);
            if r.chance(0.2) && !bot_nums.is_empty() {
                (true, format!("vtell {} {v}", r.pick(&bot_nums).0))
            } else if r.chance(0.1) {
                (true, format!("vsay {v}"))
            } else {
                (true, format!("vsay_team {v}"))
            }
        }
        _ => {
            // the admin moves a bot to the spectators and back, or the
            // player kills himself (an enemy's suicide for the bots)
            if !bot_nums.is_empty() && r.chance(0.5) {
                let (b, t) = *r.pick(&bot_nums);
                let to = if t == 3 {
                    if my_team == 0 { "free" } else { *r.pick(&["red", "blue"]) }
                } else {
                    "spectator"
                };
                (false, format!("forceteam {b} {to}"))
            } else {
                (true, "kill".to_string())
            }
        }
    }
}
