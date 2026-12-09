// The engine's side of the bots (code/server/sv_bot.c, the bot parts of
// sv_game.c, sv_client.c, sv_snapshot.c): each host has its own copy of
// the botlib (q3botlib built as lockstep-botlib, loaded from a copy of
// the file: the botlib's state is global), its import table, the bot
// client slots, their reliable command queues and snapshots. Included into
// host.rs.

extern "C" {
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *mut c_char;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn calloc(n: usize, size: usize) -> *mut c_void;
    fn free(p: *mut c_void);
    fn q3rg_botimport_set_print(cb: unsafe extern "C" fn(c_int, *const c_char));
    fn q3rg_botimport_print(type_: c_int, fmt: *mut c_char, ...);
}

/// The botlib's own types for the import and export tables (the game
/// module does not use them, so q3game has no copy). From q3botlib, not
/// lockstep-botlib's re-export: linking lockstep-botlib's rlib into the
/// test brings its engine.c's Com_Error/Com_Printf, which qcommon defines.
use q3botlib::types as bl;

pub const BOTLIB_API_VERSION: c_int = 2;
pub const PRT_MESSAGE: c_int = 1;
pub const PRT_WARNING: c_int = 2;
pub const PRT_ERROR: c_int = 3;
pub const PRT_FATAL: c_int = 4;
pub const PRT_EXIT: c_int = 5;

/// The botlib shared object cargo builds next to the test binary (a
/// dev-dependency of q3ref-game), as rust_module_path finds the modules.
pub fn botlib_path() -> std::path::PathBuf {
    let exe = std::env::current_exe().unwrap();
    let deps = exe.parent().unwrap();
    let name = "liblockstep_botlib.so";
    for d in [deps.to_path_buf(), deps.parent().unwrap().to_path_buf()] {
        if d.join(name).exists() {
            return d.join(name);
        }
    }
    panic!("{name} not found next to {}: build it (cargo build -p lockstep-botlib)", exe.display());
}

unsafe fn cur() -> &'static mut Host {
    assert!(!CURRENT.is_null(), "the botlib called the engine outside a module call");
    &mut *CURRENT
}

unsafe fn cstr_lossy(p: *const c_char) -> String {
    if p.is_null() {
        return "(null)".into();
    }
    String::from_utf8_lossy(CStr::from_ptr(p).to_bytes()).into_owned()
}

// ------------------------------------------------- the botlib's Com_*

/// Com_Printf of the botlib's object (q_shared.c's functions call it)
unsafe extern "C" fn bl_com_printf(msg: *const c_char) {
    let s = cstr_lossy(msg);
    cur().note(format!("botlib Com_Printf: {}", s.trim_end()));
}

/// Com_Error of the botlib's object: as the engine's, the server stops
unsafe extern "C" fn bl_com_error(_level: c_int, msg: *const c_char) {
    let s = cstr_lossy(msg);
    cur().error(s)
}

// ---------------------------------------------------- botlib_import_t

/// BotImport_Print (through src/botimport.c, which formats it)
unsafe extern "C" fn bi_print(type_: c_int, msg: *const c_char) {
    let s = cstr_lossy(msg);
    let h = cur();
    let text = match type_ {
        PRT_MESSAGE => s,
        PRT_WARNING => format!("^3Warning: {s}"),
        PRT_ERROR => format!("^1Error: {s}"),
        PRT_FATAL => format!("^1Fatal: {s}"),
        PRT_EXIT => h.error(format!("^1Exit: {s}")),
        _ => "unknown print type\n".into(),
    };
    h.console.extend_from_slice(text.as_bytes());
    h.note(format!("botlib print: {}", text.trim_end()));
}

unsafe fn bsp_trace_from(b: *mut g::bsp_trace_s, t: &g::trace_t) {
    let b = &mut *b;
    b.allsolid = t.allsolid;
    b.startsolid = t.startsolid;
    b.fraction = t.fraction;
    b.endpos = t.endpos;
    b.plane.dist = t.plane.dist;
    b.plane.normal = t.plane.normal;
    b.plane.signbits = t.plane.signbits;
    b.plane.type_ = t.plane.type_;
    b.surface.value = t.surfaceFlags;
    b.ent = t.entityNum;
    b.exp_dist = 0.0;
    b.sidenum = 0;
    b.contents = 0;
}

/// BotImport_Trace: SV_Trace
unsafe extern "C" fn bi_trace(bt: *mut bl::bsp_trace_t, start: *mut f32, mins: *mut f32, maxs: *mut f32, end: *mut f32, passent: c_int, contentmask: c_int) {
    let h = cur();
    h.counts.traces += 1;
    let t = h.sv_trace(start, mins, maxs, end, passent, contentmask, 0);
    bsp_trace_from(bt as *mut g::bsp_trace_s, &t);
}

/// BotImport_EntityTrace: SV_ClipToEntity
unsafe extern "C" fn bi_entity_trace(bt: *mut bl::bsp_trace_t, start: *mut f32, mins: *mut f32, maxs: *mut f32, end: *mut f32, entnum: c_int, contentmask: c_int) {
    let h = cur();
    let t = h.clip_to_entity(start, mins, maxs, end, entnum, contentmask, 0);
    bsp_trace_from(bt as *mut g::bsp_trace_s, &t);
}

unsafe extern "C" fn bi_point_contents(p: *mut f32) -> c_int {
    cur().sv_point_contents(p, -1)
}

unsafe extern "C" fn bi_in_pvs(p1: *mut f32, p2: *mut f32) -> c_int {
    cur().in_pvs(p1, p2, true) as c_int
}

unsafe extern "C" fn bi_bsp_entity_data() -> *mut c_char {
    cml::CM_EntityString()
}

/// BotImport_BSPModelMinsMaxsOrigin
unsafe extern "C" fn bi_bsp_model_mins_maxs_origin(modelnum: c_int, angles: *mut f32, outmins: *mut f32, outmaxs: *mut f32, origin: *mut f32) {
    let h = cml::CM_InlineModel(modelnum);
    let mut mins = [0f32; 3];
    let mut maxs = [0f32; 3];
    cml::CM_ModelBounds(h, mins.as_mut_ptr(), maxs.as_mut_ptr());
    //if the model is rotated
    if *angles != 0.0 || *angles.add(1) != 0.0 || *angles.add(2) != 0.0 {
        // expand for rotation
        let max = RadiusFromBounds(mins.as_ptr(), maxs.as_ptr());
        for i in 0..3 {
            mins[i] = -max;
            maxs[i] = max;
        }
    }
    if !outmins.is_null() {
        std::ptr::copy_nonoverlapping(mins.as_ptr(), outmins, 3);
    }
    if !outmaxs.is_null() {
        std::ptr::copy_nonoverlapping(maxs.as_ptr(), outmaxs, 3);
    }
    if !origin.is_null() {
        std::ptr::write_bytes(origin, 0, 3);
    }
}

/// BotClientCommand: SV_ExecuteClientCommand(cl, command, qtrue)
unsafe extern "C" fn bi_bot_client_command(client: c_int, command: *mut c_char) {
    let h = cur();
    let text = read_cstr(command as *const u8);
    h.note(format!("bot client {client} command \"{}\"", String::from_utf8_lossy(&text)));
    if [&b"say"[..], b"tell", b"vsay", b"vtell"].iter().any(|p| text.starts_with(p)) {
        h.counts.bot_chats += 1;
    }
    if client < 0 || client as usize >= MAX_CLIENTS {
        h.error(format!("BotClientCommand: bad client {client}"));
    }
    h.client_command(client as usize, &text);
}

/// BotImport_GetMemory: Z_TagMalloc (zeroed here: the zone's leftovers
/// would differ between the hosts)
unsafe extern "C" fn bi_get_memory(size: c_int) -> *mut c_void {
    let h = cur();
    let p = calloc(1, size.max(1) as usize);
    h.zone.insert(p as usize);
    p
}

unsafe extern "C" fn bi_free_memory(p: *mut c_void) {
    let h = cur();
    if !h.zone.remove(&(p as usize)) {
        h.error("Z_Free: freed a pointer not allocated".into());
    }
    free(p);
}

/// Z_AvailableMemory: a fixed amount
unsafe extern "C" fn bi_available_memory() -> c_int {
    16 << 20
}

/// BotImport_HunkAlloc: Hunk_Alloc (zeroed), freed when the server
/// spawns again (Hunk_Clear)
unsafe extern "C" fn bi_hunk_alloc(size: c_int) -> *mut c_void {
    let h = cur();
    if h.hunk_mark {
        h.error("SV_Bot_HunkAlloc: Alloc with marks already set\n".into());
    }
    let p = calloc(1, size.max(1) as usize);
    h.hunk.push(p);
    p
}

unsafe extern "C" fn bi_fs_fopen_file(qpath: *const c_char, f: *mut c_int, mode: bl::fsMode_t) -> c_int {
    qcommon::files::FS_FOpenFileByMode(qpath, f, mode as c_int)
}
unsafe extern "C" fn bi_fs_read(buffer: *mut c_void, len: c_int, f: c_int) -> c_int {
    qcommon::files::FS_Read2(buffer, len, f)
}
unsafe extern "C" fn bi_fs_write(buffer: *const c_void, len: c_int, f: c_int) -> c_int {
    qcommon::files::FS_Write(buffer, len, f)
}
unsafe extern "C" fn bi_fs_fclose_file(f: c_int) {
    qcommon::files::FS_FCloseFile(f)
}
unsafe extern "C" fn bi_fs_seek(f: c_int, offset: std::ffi::c_long, origin: c_int) -> c_int {
    qcommon::files::FS_Seek(f, offset, origin)
}

/// BotImport_DebugLineCreate: BotImport_DebugPolygonCreate(0, 0, points)
unsafe extern "C" fn bi_debug_line_create() -> c_int {
    cur().debug_polygon_create()
}
unsafe extern "C" fn bi_debug_line_delete(line: c_int) {
    cur().debug_polygon_delete(line)
}
/// BotImport_DebugLineShow: BotImport_DebugPolygonShow (the polygon's
/// points are only drawn, which this engine does not)
unsafe extern "C" fn bi_debug_line_show(line: c_int, _start: *mut f32, _end: *mut f32, _color: c_int) {
    cur().debug_polygon_show(line)
}
unsafe extern "C" fn bi_debug_polygon_create(_color: c_int, _num_points: c_int, _points: *mut [f32; 3]) -> c_int {
    cur().debug_polygon_create()
}
unsafe extern "C" fn bi_debug_polygon_delete(id: c_int) {
    cur().debug_polygon_delete(id)
}

impl Drop for Host {
    fn drop(&mut self) {
        unsafe { self.free_botlib() }
    }
}

impl Host {
    /// SV_BotInitBotLib: a copy of the botlib for this host, and its
    /// import table.
    pub unsafe fn init_botlib(&mut self, tag: &str) {
        let src = botlib_path();
        let dir = std::env::temp_dir().join(format!("q3lockstep-botlib-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // a name of its own each time: dlopen gives back an object already
        // loaded under the same name, with its state
        static mut LOADS: u32 = 0;
        LOADS += 1;
        let to = dir.join(format!("{tag}-{LOADS}-liblockstep_botlib.so"));
        std::fs::copy(&src, &to).unwrap();
        let p = std::ffi::CString::new(to.to_str().unwrap()).unwrap();
        // RTLD_NOW | RTLD_LOCAL | RTLD_DEEPBIND
        let handle = dlopen(p.as_ptr(), 2 | 8);
        let _ = std::fs::remove_file(&to);
        let _ = std::fs::remove_dir(&dir);
        if handle.is_null() {
            panic!("dlopen {}: {}", to.display(), cstr_lossy(dlerror()));
        }
        self.botlib_handle = handle;
        let hooks = dlsym(handle, c"lockstep_botlib_set_hooks".as_ptr());
        let get_api = dlsym(handle, c"lockstep_GetBotLibAPI".as_ptr());
        assert!(!hooks.is_null() && !get_api.is_null(), "liblockstep_botlib.so: missing exports");
        let hooks: unsafe extern "C" fn(unsafe extern "C" fn(*const c_char), unsafe extern "C" fn(c_int, *const c_char)) =
            std::mem::transmute(hooks);
        hooks(bl_com_printf, bl_com_error);
        q3rg_botimport_set_print(bi_print);
        // sv_bot.c's debugpolygons: bot_maxdebugpolys (2) of them
        self.debug_polys = vec![false; 2];
        let im = &mut *(&mut *self.botlib_import as *mut bl::botlib_import_s);
        im.Print = Some(q3rg_botimport_print);
        im.Trace = Some(bi_trace);
        im.EntityTrace = Some(bi_entity_trace);
        im.PointContents = Some(bi_point_contents);
        im.inPVS = Some(bi_in_pvs);
        im.BSPEntityData = Some(bi_bsp_entity_data);
        im.BSPModelMinsMaxsOrigin = Some(bi_bsp_model_mins_maxs_origin);
        im.BotClientCommand = Some(bi_bot_client_command);
        im.GetMemory = Some(bi_get_memory);
        im.FreeMemory = Some(bi_free_memory);
        im.AvailableMemory = Some(bi_available_memory);
        im.HunkAlloc = Some(bi_hunk_alloc);
        im.FS_FOpenFile = Some(bi_fs_fopen_file);
        im.FS_Read = Some(bi_fs_read);
        im.FS_Write = Some(bi_fs_write);
        im.FS_FCloseFile = Some(bi_fs_fclose_file);
        im.FS_Seek = Some(bi_fs_seek);
        im.DebugLineCreate = Some(bi_debug_line_create);
        im.DebugLineDelete = Some(bi_debug_line_delete);
        im.DebugLineShow = Some(bi_debug_line_show);
        im.DebugPolygonCreate = Some(bi_debug_polygon_create);
        im.DebugPolygonDelete = Some(bi_debug_polygon_delete);
        let get_api: unsafe extern "C" fn(c_int, *mut c_void) -> *mut c_void = std::mem::transmute(get_api);
        // GetBotLibAPI may print (through the import): make the host current
        let was = CURRENT;
        CURRENT = self as *mut Host;
        self.botlib_export = get_api(BOTLIB_API_VERSION, im as *mut bl::botlib_import_s as *mut c_void) as *mut bl::botlib_export_s;
        CURRENT = was;
        assert!(!self.botlib_export.is_null(), "GetBotLibAPI failed");
    }

    /// The botlib's memory, and the botlib itself, when the host goes.
    pub unsafe fn free_botlib(&mut self) {
        for p in self.hunk.drain(..) {
            free(p);
        }
        for p in self.zone.drain() {
            free(p as *mut c_void);
        }
        self.botlib_export = null_mut();
        if !self.botlib_handle.is_null() {
            dlclose(self.botlib_handle);
            self.botlib_handle = null_mut();
        }
    }

    /// Hunk_Clear (SV_SpawnServer): the botlib's hunk memory goes
    pub unsafe fn hunk_clear(&mut self) {
        for p in self.hunk.drain(..) {
            free(p);
        }
        self.hunk_mark = false;
    }

    /// BotImport_DebugPolygonCreate
    fn debug_polygon_create(&mut self) -> c_int {
        if self.debug_polys.is_empty() {
            return 0;
        }
        let mut i = 1;
        while i < self.debug_polys.len() {
            if !self.debug_polys[i] {
                break;
            }
            i += 1;
        }
        if i >= self.debug_polys.len() {
            return 0;
        }
        self.debug_polys[i] = true;
        i as c_int
    }

    /// BotImport_DebugPolygonShow (an id out of range: the C writes past
    /// the array; nothing here)
    fn debug_polygon_show(&mut self, id: c_int) {
        if let Some(p) = self.debug_polys.get_mut(id as usize) {
            *p = true;
        }
    }

    /// BotImport_DebugPolygonDelete
    fn debug_polygon_delete(&mut self, id: c_int) {
        if let Some(p) = self.debug_polys.get_mut(id as usize) {
            *p = false;
        }
    }

    /// SV_ClipToEntity
    pub unsafe fn clip_to_entity(&mut self, start: *const f32, mins: *const f32, maxs: *const f32, end: *const f32, entity_num: i32, contentmask: i32, capsule: i32) -> g::trace_t {
        let touch = self.gentity(entity_num);
        let mut trace: qcommon::sys::trace_t = std::mem::zeroed();
        // if it doesn't have any brushes of a type we
        // are looking for, ignore it
        if contentmask & (*touch).r.contents == 0 {
            trace.fraction = 1.0;
            return std::mem::transmute::<qcommon::sys::trace_t, g::trace_t>(trace);
        }
        // might intersect, so do an exact clip
        let ch = self.clip_handle(touch);
        let origin = (*touch).r.currentOrigin;
        let zero = [0f32; 3];
        let angles = if (*touch).r.bmodel == 0 { zero } else { (*touch).r.currentAngles };
        cmtr::CM_TransformedBoxTrace(
            &mut trace,
            start,
            end,
            mins as *mut f32,
            maxs as *mut f32,
            ch,
            contentmask,
            origin.as_ptr(),
            angles.as_ptr(),
            capsule,
        );
        if trace.fraction < 1.0 {
            trace.entityNum = (*touch).s.number;
        }
        std::mem::transmute::<qcommon::sys::trace_t, g::trace_t>(trace)
    }

    // ------------------------------------------------- bot clients

    /// SV_BotAllocateClient
    pub unsafe fn bot_allocate_client(&mut self) -> i32 {
        // find a client slot
        let maxc = self.maxclients();
        let Some(i) = (0..maxc).find(|&i| self.clients[i].state == CState::Free) else {
            return -1;
        };
        let ent = self.gentity(i as i32);
        (*ent).s.number = i as i32;
        let c = &mut self.clients[i];
        c.gentity = true;
        c.state = CState::Active;
        c.bot = true;
        self.note(format!("bot client {i} allocated"));
        i as i32
    }

    /// SV_BotFreeClient
    pub unsafe fn bot_free_client(&mut self, n: i32) {
        if n < 0 || n as usize >= self.maxclients() {
            self.error(format!("SV_BotFreeClient: bad clientNum: {n}"));
        }
        let i = n as usize;
        self.clients[i].state = CState::Free;
        self.clients[i].name.clear();
        if self.clients[i].gentity {
            (*self.gentity(n)).r.svFlags &= !SVF_BOT;
        }
        self.note(format!("bot client {i} freed"));
    }

    /// Whether client i's entity is a bot's (cl->gentity->r.svFlags & SVF_BOT)
    pub unsafe fn is_bot_entity(&self, i: usize) -> bool {
        self.clients[i].gentity && self.gentity_size != 0 && (*self.gentity(i as i32)).r.svFlags & SVF_BOT != 0
    }

    // ------------------------------------------- reliable commands

    /// SV_AddServerCommand
    pub unsafe fn add_server_command(&mut self, i: usize, cmd: &[u8]) {
        let c = &mut self.clients[i];
        c.rel_seq = c.rel_seq.wrapping_add(1);
        // if we would be losing an old command that hasn't been acknowledged,
        // we must drop the connection
        // we check == instead of >= so a broadcast print added by SV_DropClient()
        // doesn't cause a recursive drop client
        if c.rel_seq.wrapping_sub(c.rel_ack) == MAX_RELIABLE_COMMANDS as i32 + 1 {
            self.note(format!("client {i}: server command overflow"));
            self.drop_client(i, b"Server command overflow");
            return;
        }
        let index = (c.rel_seq as usize) & (MAX_RELIABLE_COMMANDS - 1);
        let mut v = cmd.to_vec();
        v.truncate(MAX_STRING_CHARS - 1);
        c.rel_cmds[index] = v;
        // a scripted client acknowledges all it is sent while connected
        if !c.bot && c.state >= CState::Connected {
            c.rel_ack = c.rel_seq;
        }
    }

    /// SV_SendServerCommand
    pub unsafe fn send_server_command(&mut self, cl: Option<usize>, msg: &[u8]) {
        let mut m = msg.to_vec();
        m.truncate(MAX_MSGLEN - 1);
        if let Some(i) = cl {
            self.add_server_command(i, &m);
            return;
        }
        // send the data to all relevent clients
        for j in 0..self.maxclients() {
            if self.clients[j].state < CState::Primed {
                continue;
            }
            self.add_server_command(j, &m);
        }
    }

    /// SV_BotGetConsoleMessage
    pub unsafe fn bot_get_console_message(&mut self, client: i32, buf: *mut u8, size: i32) -> i32 {
        if client < 0 || client as usize >= MAX_CLIENTS {
            self.error(format!("SV_BotGetConsoleMessage: bad client {client}"));
        }
        let c = &mut self.clients[client as usize];
        if c.rel_ack == c.rel_seq {
            return 0;
        }
        c.rel_ack = c.rel_ack.wrapping_add(1);
        let index = (c.rel_ack as usize) & (MAX_RELIABLE_COMMANDS - 1);
        if c.rel_cmds[index].is_empty() {
            return 0;
        }
        let s = c.rel_cmds[index].clone();
        self.strncpyz(buf, &s, size);
        1
    }

    /// SV_BotGetSnapshotEntity
    pub fn bot_get_snapshot_entity(&self, client: i32, sequence: i32) -> i32 {
        let Some(c) = self.clients.get(client as usize) else {
            return -1;
        };
        if sequence < 0 || sequence as usize >= c.snap.len() {
            return -1;
        }
        c.snap[sequence as usize]
    }

    /// SV_BotFrame
    pub unsafe fn bot_frame(&mut self, time: i32) {
        if !self.bot_enable {
            return;
        }
        //NOTE: maybe the game is already shutdown
        if !self.running || self.ended.is_some() {
            return;
        }
        self.vm_call(BOTAI_START_FRAME, &[time]);
    }

    // ---------------------------------------------------- snapshots

    /// SV_SendClientMessages, for the bots only: SV_BuildClientSnapshot
    /// (the entities the bot can see, which BOTLIB_GET_SNAPSHOT_ENTITY
    /// gives); the scripted clients get no snapshots.
    pub unsafe fn bot_snapshots(&mut self) {
        if self.gentity_size == 0 {
            return;
        }
        let top = self.depth == 0;
        if top {
            self.enter();
        }
        for i in 0..self.maxclients() {
            if self.clients[i].state == CState::Free {
                continue;
            }
            if !self.is_bot_entity(i) {
                continue;
            }
            self.build_client_snapshot(i);
            if self.ended.is_some() {
                break;
            }
        }
        if top {
            self.leave();
        }
    }

    /// SV_BuildClientSnapshot: the entity numbers only
    unsafe fn build_client_snapshot(&mut self, i: usize) {
        // bump the counter used to prevent double adding
        self.snapshot_counter = self.snapshot_counter.wrapping_add(1);
        self.clients[i].snap.clear();
        if !self.clients[i].gentity || self.clients[i].state == CState::Zombie {
            return;
        }
        // grab the current playerState_t
        let ps = *self.game_client(i as i32);
        // never send client's own entity, because it can
        // be regenerated from the playerstate
        let client_num = ps.clientNum;
        if client_num < 0 || client_num >= MAX_GENTITIES as i32 {
            self.error("SV_SvEntityForGentity: bad gEnt".into());
        }
        self.sv_ents[client_num as usize].snapshot_counter = self.snapshot_counter;
        // find the client's viewpoint
        let mut org = ps.origin;
        org[2] += ps.viewheight as f32;
        let mut nums: Vec<i32> = Vec::new();
        // add all the entities directly visible to the eye, which
        // may include portal entities that merge other viewpoints
        self.add_entities_visible_from_point(org, client_num, &mut nums);
        nums.sort();
        self.clients[i].snap = nums;
    }

    /// SV_AddEntitiesVisibleFromPoint
    unsafe fn add_entities_visible_from_point(&mut self, origin: [f32; 3], client_num: i32, nums: &mut Vec<i32>) {
        let leafnum = cmt::CM_PointLeafnum(origin.as_ptr());
        let clientarea = cml::CM_LeafArea(leafnum);
        let clientcluster = cml::CM_LeafCluster(leafnum);
        let clientpvs = cmt::CM_ClusterPVS(clientcluster);
        for e in 0..self.num_entities.max(0) {
            let ent = self.gentity(e);
            // never send entities that aren't linked in
            if (*ent).r.linked == 0 {
                continue;
            }
            if (*ent).s.number != e {
                (*ent).s.number = e;
            }
            let flags = (*ent).r.svFlags;
            // entities can be flagged to explicitly not be sent to the client
            if flags & SVF_NOCLIENT != 0 {
                continue;
            }
            // entities can be flagged to be sent to only one client
            if flags & SVF_SINGLECLIENT != 0 && (*ent).r.singleClient != client_num {
                continue;
            }
            // entities can be flagged to be sent to everyone but one client
            if flags & SVF_NOTSINGLECLIENT != 0 && (*ent).r.singleClient == client_num {
                continue;
            }
            // entities can be flagged to be sent to a given mask of clients
            if flags & SVF_CLIENTMASK != 0 {
                if client_num >= 32 {
                    self.error("SVF_CLIENTMASK: cientNum > 32\n".into());
                }
                if !(*ent).r.singleClient & (1 << client_num) != 0 {
                    continue;
                }
            }
            let sv = self.sv_entity(ent);
            // don't double add an entity through portals
            if self.sv_ents[sv].snapshot_counter == self.snapshot_counter {
                continue;
            }
            // broadcast entities are always sent
            if flags & SVF_BROADCAST != 0 {
                self.add_ent_to_snapshot(sv, ent, nums);
                continue;
            }
            let se = self.sv_ents[sv];
            // ignore if not touching a PV leaf
            // check area
            if cmt::CM_AreasConnected(clientarea, se.areanum) == 0 {
                // doors can legally straddle two areas, so
                // we may need to check another one
                if cmt::CM_AreasConnected(clientarea, se.areanum2) == 0 {
                    continue; // blocked by a door
                }
            }
            // check individual leafs
            if se.num_clusters == 0 {
                continue;
            }
            let bit = |l: i32| *clientpvs.offset((l >> 3) as isize) & (1 << (l & 7)) != 0;
            let mut l = 0;
            let mut i = 0;
            while i < se.num_clusters {
                l = se.clusternums[i as usize];
                if bit(l) {
                    break;
                }
                i += 1;
            }
            // if we haven't found it to be visible,
            // check overflow clusters that coudln't be stored
            if i == se.num_clusters {
                if se.last_cluster != 0 {
                    while l <= se.last_cluster {
                        if bit(l) {
                            break;
                        }
                        l += 1;
                    }
                    if l == se.last_cluster {
                        continue; // not visible
                    }
                } else {
                    continue;
                }
            }
            // add it
            self.add_ent_to_snapshot(sv, ent, nums);
            // if its a portal entity, add everything visible from its camera position
            if flags & SVF_PORTAL != 0 {
                let g1 = (*ent).s.generic1;
                if g1 != 0 {
                    let o = (*ent).s.origin;
                    let dir = [o[0] - origin[0], o[1] - origin[1], o[2] - origin[2]];
                    let len2 = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
                    if len2 > g1 as f32 * g1 as f32 {
                        continue;
                    }
                }
                let o2 = (*ent).s.origin2;
                self.add_entities_visible_from_point(o2, client_num, nums);
            }
        }
    }

    /// How many libc rand() calls this host's modules (the game and its
    /// botlib) have made since G_InitGame's srand(randomSeed): libc's own
    /// generator run from that seed until its state is this host's. None
    /// past 50 million.
    pub unsafe fn rand_calls(&self) -> Option<u64> {
        let mut buf = [0u32; 64];
        initstate(self.random_seed as u32, buf.as_mut_ptr() as *mut c_char, 256);
        let want: &[u32] = std::slice::from_raw_parts(self.rand_state.as_ptr().add(4) as *const u32, 63);
        let mut found = None;
        for n in 0..50_000_000u64 {
            if buf[1..] == *want {
                found = Some(n);
                break;
            }
            random();
        }
        rand_idle();
        found
    }

    /// SV_AddEntToSnapshot
    unsafe fn add_ent_to_snapshot(&mut self, sv: usize, ent: *const g::sharedEntity_t, nums: &mut Vec<i32>) {
        // if we have already added this entity to this snapshot, don't add again
        if self.sv_ents[sv].snapshot_counter == self.snapshot_counter {
            return;
        }
        self.sv_ents[sv].snapshot_counter = self.snapshot_counter;
        // if we are full, silently discard entities
        if nums.len() == MAX_SNAPSHOT_ENTITIES {
            return;
        }
        nums.push((*ent).s.number);
    }
}
