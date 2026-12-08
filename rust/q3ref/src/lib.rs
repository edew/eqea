//! The original C of the ported files, as `ref_*` functions, for
//! comparison tests. Not linked into the game.
//! Part of the GPL Quake III Arena source port, GPLv2 or later.
use std::ffi::{c_char, c_int, c_uint, c_void};

extern "C" {
    pub fn ref_Com_BlockChecksum(buffer: *const c_void, length: c_int) -> c_uint;
    pub fn ref_Com_BlockChecksumKey(buffer: *const c_void, length: c_int, key: c_int) -> c_uint;

    pub fn ref_sizeof_huffman_t() -> usize;
    pub fn ref_sizeof_node_t() -> usize;
    pub fn ref_Huff_Init(huff: *mut c_void);
    pub fn ref_Huff_addRef(huff: *mut c_void, ch: u8);
    pub fn ref_Huff_offsetTransmit(huff: *mut c_void, ch: c_int, fout: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_offsetReceive(
        node: *mut c_void,
        ch: *mut c_int,
        fin: *mut u8,
        offset: *mut c_int,
    );
    pub fn ref_Huff_putBit(bit: c_int, fout: *mut u8, offset: *mut c_int);
    pub fn ref_Huff_getBit(fin: *mut u8, offset: *mut c_int) -> c_int;
    pub fn ref_Huff_Compress(mbuf: *mut c_void, offset: c_int);
    pub fn ref_Huff_Decompress(mbuf: *mut c_void, offset: c_int);

    // msg.c. Every pointer is the C struct: msg_t, usercmd_t, entityState_t
    // or playerState_t, whose layout qcommon::sys has.
    pub fn ref_MSG_Init(buf: *mut c_void, data: *mut u8, length: c_int);
    pub fn ref_MSG_InitOOB(buf: *mut c_void, data: *mut u8, length: c_int);
    pub fn ref_MSG_BeginReading(msg: *mut c_void);
    pub fn ref_MSG_BeginReadingOOB(msg: *mut c_void);
    pub fn ref_MSG_Bitstream(msg: *mut c_void);
    pub fn ref_MSG_WriteBits(msg: *mut c_void, value: c_int, bits: c_int);
    pub fn ref_MSG_ReadBits(msg: *mut c_void, bits: c_int) -> c_int;
    pub fn ref_MSG_WriteChar(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteByte(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteShort(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteLong(msg: *mut c_void, c: c_int);
    pub fn ref_MSG_WriteFloat(msg: *mut c_void, f: f32);
    pub fn ref_MSG_WriteData(msg: *mut c_void, data: *const c_void, length: c_int);
    pub fn ref_MSG_WriteString(msg: *mut c_void, s: *const c_char);
    pub fn ref_MSG_WriteBigString(msg: *mut c_void, s: *const c_char);
    pub fn ref_MSG_WriteAngle(msg: *mut c_void, f: f32);
    pub fn ref_MSG_WriteAngle16(msg: *mut c_void, f: f32);
    pub fn ref_MSG_ReadChar(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadByte(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadShort(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadLong(msg: *mut c_void) -> c_int;
    pub fn ref_MSG_ReadFloat(msg: *mut c_void) -> f32;
    pub fn ref_MSG_ReadString(msg: *mut c_void) -> *mut c_char;
    pub fn ref_MSG_ReadBigString(msg: *mut c_void) -> *mut c_char;
    pub fn ref_MSG_ReadStringLine(msg: *mut c_void) -> *mut c_char;
    pub fn ref_MSG_ReadAngle16(msg: *mut c_void) -> f32;
    pub fn ref_MSG_ReadData(msg: *mut c_void, data: *mut c_void, len: c_int);
    pub fn ref_MSG_WriteDelta(msg: *mut c_void, old: c_int, new: c_int, bits: c_int);
    pub fn ref_MSG_ReadDelta(msg: *mut c_void, old: c_int, bits: c_int) -> c_int;
    pub fn ref_MSG_WriteDeltaFloat(msg: *mut c_void, old: f32, new: f32);
    pub fn ref_MSG_ReadDeltaFloat(msg: *mut c_void, old: f32) -> f32;
    pub fn ref_MSG_WriteDeltaKey(msg: *mut c_void, key: c_int, old: c_int, new: c_int, bits: c_int);
    pub fn ref_MSG_ReadDeltaKey(msg: *mut c_void, key: c_int, old: c_int, bits: c_int) -> c_int;
    pub fn ref_MSG_WriteDeltaKeyFloat(msg: *mut c_void, key: c_int, old: f32, new: f32);
    pub fn ref_MSG_ReadDeltaKeyFloat(msg: *mut c_void, key: c_int, old: f32) -> f32;
    pub fn ref_MSG_WriteDeltaUsercmd(msg: *mut c_void, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_ReadDeltaUsercmd(msg: *mut c_void, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_WriteDeltaUsercmdKey(
        msg: *mut c_void,
        key: c_int,
        from: *mut c_void,
        to: *mut c_void,
    );
    pub fn ref_MSG_ReadDeltaUsercmdKey(
        msg: *mut c_void,
        key: c_int,
        from: *mut c_void,
        to: *mut c_void,
    );
    pub fn ref_MSG_WriteDeltaEntity(
        msg: *mut c_void,
        from: *mut c_void,
        to: *mut c_void,
        force: c_int,
    );
    pub fn ref_MSG_ReadDeltaEntity(
        msg: *mut c_void,
        from: *mut c_void,
        to: *mut c_void,
        number: c_int,
    );
    pub fn ref_MSG_WriteDeltaPlayerstate(msg: *mut c_void, from: *mut c_void, to: *mut c_void);
    pub fn ref_MSG_ReadDeltaPlayerstate(msg: *mut c_void, from: *mut c_void, to: *mut c_void);

    // test shims (shim.c, cvar_ref.c)
    pub fn ref_shim_take_output(buf: *mut c_char, size: c_int) -> c_int;
    pub fn ref_shim_set_running(cl: c_int, sv: c_int);
    pub fn ref_cmd_reset();
    pub fn ref_cmd_set_args(packed: *const c_char, len: c_int, count: c_int);
    pub fn ref_cvar_reset();
    pub fn ref_cvar_indexes_base() -> *mut c_void;
    pub fn ref_cvar_list() -> *mut c_void;
    pub fn ref_cvar_modified_flags() -> c_int;

    // cvar.c; every cvar pointer is a cvar_t, every vmCvar a vmCvar_t
    pub static mut ref_cvar_numIndexes: c_int;
    pub fn ref_Cvar_Init();
    pub fn ref_Cvar_Get(name: *const c_char, value: *const c_char, flags: c_int) -> *mut c_void;
    pub fn ref_Cvar_Set2(name: *const c_char, value: *const c_char, force: c_int) -> *mut c_void;
    pub fn ref_Cvar_Set(name: *const c_char, value: *const c_char);
    pub fn ref_Cvar_SetLatched(name: *const c_char, value: *const c_char);
    pub fn ref_Cvar_SetValue(name: *const c_char, value: f32);
    pub fn ref_Cvar_Reset(name: *const c_char);
    pub fn ref_Cvar_SetCheatState();
    pub fn ref_Cvar_Command() -> c_int;
    pub fn ref_Cvar_Toggle_f();
    pub fn ref_Cvar_Set_f();
    pub fn ref_Cvar_SetU_f();
    pub fn ref_Cvar_SetS_f();
    pub fn ref_Cvar_SetA_f();
    pub fn ref_Cvar_Reset_f();
    pub fn ref_Cvar_List_f();
    pub fn ref_Cvar_Restart_f();
    pub fn ref_Cvar_WriteVariables(f: c_int);
    pub fn ref_Cvar_InfoString(bit: c_int) -> *mut c_char;
    pub fn ref_Cvar_InfoString_Big(bit: c_int) -> *mut c_char;
    pub fn ref_Cvar_InfoStringBuffer(bit: c_int, buff: *mut c_char, size: c_int);
    pub fn ref_Cvar_Register(
        vm: *mut c_void,
        name: *const c_char,
        value: *const c_char,
        flags: c_int,
    );
    pub fn ref_Cvar_Update(vm: *mut c_void);
    pub fn ref_Cvar_VariableValue(name: *const c_char) -> f32;
    pub fn ref_Cvar_VariableIntegerValue(name: *const c_char) -> c_int;
    pub fn ref_Cvar_VariableString(name: *const c_char) -> *mut c_char;
    pub fn ref_Cvar_VariableStringBuffer(name: *const c_char, buf: *mut c_char, size: c_int);
    pub fn ref_Cvar_CommandCompletion(cb: Option<unsafe extern "C" fn(*const c_char)>);

    // cmd.c
    pub static mut ref_cmd_text: RefCmdText;
    pub static mut ref_cmd_wait: c_int;
    pub fn ref_Cbuf_Init();
    pub fn ref_Cbuf_AddText(text: *const c_char);
    pub fn ref_Cbuf_InsertText(text: *const c_char);
    pub fn ref_Cbuf_ExecuteText(exec_when: c_int, text: *const c_char);
    pub fn ref_Cbuf_Execute();
    pub fn ref_Cmd_Init();
    pub fn ref_Cmd_Argc() -> c_int;
    pub fn ref_Cmd_Argv(arg: c_int) -> *mut c_char;
    pub fn ref_Cmd_ArgvBuffer(arg: c_int, buffer: *mut c_char, len: c_int);
    pub fn ref_Cmd_Args() -> *mut c_char;
    pub fn ref_Cmd_ArgsFrom(arg: c_int) -> *mut c_char;
    pub fn ref_Cmd_ArgsBuffer(buffer: *mut c_char, len: c_int);
    pub fn ref_Cmd_Cmd() -> *mut c_char;
    pub fn ref_Cmd_TokenizeString(text: *const c_char);
    pub fn ref_Cmd_AddCommand(name: *const c_char, function: Option<unsafe extern "C" fn()>);
    pub fn ref_Cmd_RemoveCommand(name: *const c_char);
    pub fn ref_Cmd_CommandCompletion(cb: Option<unsafe extern "C" fn(*const c_char)>);
    pub fn ref_Cmd_ExecuteString(text: *const c_char);
}

extern "C" {
    // unzip.c; handles are unz_s, the info structs qcommon::sys's
    pub fn ref_unzOpen(path: *const c_char) -> *mut c_void;
    pub fn ref_unzReOpen(path: *const c_char, file: *mut c_void) -> *mut c_void;
    pub fn ref_unzClose(file: *mut c_void) -> c_int;
    pub fn ref_unzGetGlobalInfo(file: *mut c_void, info: *mut c_void) -> c_int;
    pub fn ref_unzGetCurrentFileInfo(
        file: *mut c_void,
        info: *mut c_void,
        name: *mut c_char,
        name_size: std::ffi::c_ulong,
        extra: *mut c_void,
        extra_size: std::ffi::c_ulong,
        comment: *mut c_char,
        comment_size: std::ffi::c_ulong,
    ) -> c_int;
    pub fn ref_unzGoToFirstFile(file: *mut c_void) -> c_int;
    pub fn ref_unzGoToNextFile(file: *mut c_void) -> c_int;
    pub fn ref_unzGetCurrentFileInfoPosition(
        file: *mut c_void,
        pos: *mut std::ffi::c_ulong,
    ) -> c_int;
    pub fn ref_unzSetCurrentFileInfoPosition(file: *mut c_void, pos: std::ffi::c_ulong) -> c_int;
    pub fn ref_unzLocateFile(file: *mut c_void, name: *const c_char, case: c_int) -> c_int;
    pub fn ref_unzOpenCurrentFile(file: *mut c_void) -> c_int;
    pub fn ref_unzReadCurrentFile(file: *mut c_void, buf: *mut c_void, len: u32) -> c_int;
    pub fn ref_unztell(file: *mut c_void) -> std::ffi::c_long;
    pub fn ref_unzeof(file: *mut c_void) -> c_int;
    pub fn ref_unzCloseCurrentFile(file: *mut c_void) -> c_int;
    pub fn ref_unzGetGlobalComment(
        file: *mut c_void,
        comment: *mut c_char,
        size: std::ffi::c_ulong,
    ) -> c_int;
    pub fn ref_unzStringFileNameCompare(a: *const c_char, b: *const c_char, case: c_int) -> c_int;
    pub fn ref_unzGetLocalExtrafield(file: *mut c_void, buf: *mut c_void, len: u32) -> c_int;
}

/// cmd_t in cmd.c.
#[repr(C)]
pub struct RefCmdText {
    pub data: *mut u8,
    pub maxsize: c_int,
    pub cursize: c_int,
}

extern "C" {
    // files.c, from fs_ref.c
    pub fn ref_fs_reset();
    pub fn ref_fs_counts(which: c_int) -> c_int;
    pub fn ref_fs_handle(h: c_int, out: *mut c_int) -> *const c_char;
    pub fn ref_shim_set_fully_initialized(on: c_int);
    pub fn ref_FS_Initialized() -> c_int;
    pub fn ref_FS_InitFilesystem();
    pub fn ref_FS_Shutdown(closemfp: c_int);
    pub fn ref_FS_Restart(checksum_feed: c_int);
    pub fn ref_FS_ConditionalRestart(checksum_feed: c_int) -> c_int;
    pub fn ref_FS_LoadStack() -> c_int;
    pub fn ref_FS_FOpenFileRead(name: *const c_char, file: *mut c_int, unique: c_int) -> c_int;
    pub fn ref_FS_FOpenFileByMode(name: *const c_char, file: *mut c_int, mode: c_int) -> c_int;
    pub fn ref_FS_FOpenFileWrite(name: *const c_char) -> c_int;
    pub fn ref_FS_FOpenFileAppend(name: *const c_char) -> c_int;
    pub fn ref_FS_SV_FOpenFileRead(name: *const c_char, file: *mut c_int) -> c_int;
    pub fn ref_FS_SV_FOpenFileWrite(name: *const c_char) -> c_int;
    pub fn ref_FS_Read(buf: *mut c_void, len: c_int, f: c_int) -> c_int;
    pub fn ref_FS_Read2(buf: *mut c_void, len: c_int, f: c_int) -> c_int;
    pub fn ref_FS_Write(buf: *const c_void, len: c_int, f: c_int) -> c_int;
    pub fn ref_FS_Printf(f: c_int, fmt: *const c_char, ...);
    pub fn ref_FS_Seek(f: c_int, offset: std::ffi::c_long, origin: c_int) -> c_int;
    pub fn ref_FS_FTell(f: c_int) -> c_int;
    pub fn ref_FS_filelength(f: c_int) -> c_int;
    pub fn ref_FS_Flush(f: c_int);
    pub fn ref_FS_ForceFlush(f: c_int);
    pub fn ref_FS_FCloseFile(f: c_int);
    pub fn ref_FS_ReadFile(name: *const c_char, buffer: *mut *mut c_void) -> c_int;
    pub fn ref_FS_FreeFile(buffer: *mut c_void);
    pub fn ref_FS_WriteFile(name: *const c_char, buffer: *const c_void, size: c_int);
    pub fn ref_FS_FileIsInPAK(name: *const c_char, checksum: *mut c_int) -> c_int;
    pub fn ref_FS_Rename(from: *const c_char, to: *const c_char);
    pub fn ref_FS_SV_Rename(from: *const c_char, to: *const c_char);
    pub fn ref_FS_FileExists(name: *const c_char) -> c_int;
    pub fn ref_FS_SV_FileExists(name: *const c_char) -> c_int;
    pub fn ref_FS_ListFilteredFiles(path: *const c_char, ext: *const c_char, filter: *mut c_char, n: *mut c_int) -> *mut *mut c_char;
    pub fn ref_FS_FreeFileList(list: *mut *mut c_char);
    pub fn ref_FS_SortFileList(list: *mut *mut c_char, n: c_int);
    pub fn ref_FS_GetFileList(path: *const c_char, ext: *const c_char, buf: *mut c_char, size: c_int) -> c_int;
    pub fn ref_FS_GamePureChecksum() -> *const c_char;
    pub fn ref_FS_LoadedPakChecksums() -> *const c_char;
    pub fn ref_FS_LoadedPakNames() -> *const c_char;
    pub fn ref_FS_LoadedPakPureChecksums() -> *const c_char;
    pub fn ref_FS_ReferencedPakChecksums() -> *const c_char;
    pub fn ref_FS_ReferencedPakPureChecksums() -> *const c_char;
    pub fn ref_FS_ReferencedPakNames() -> *const c_char;
    pub fn ref_FS_ClearPakReferences(flags: c_int);
    pub fn ref_FS_PureServerSetLoadedPaks(sums: *const c_char, names: *const c_char);
    pub fn ref_FS_PureServerSetReferencedPaks(sums: *const c_char, names: *const c_char);
    pub fn ref_FS_ComparePaks(needed: *mut c_char, len: c_int, dlstring: c_int) -> c_int;
    pub fn ref_FS_FilenameCompare(a: *const c_char, b: *const c_char) -> c_int;
    pub fn ref_FS_PathCmp(a: *const c_char, b: *const c_char) -> c_int;
    pub fn ref_FS_idPak(pak: *mut c_char, base: *mut c_char) -> c_int;
}

/// CM_DrawDebugSurface's callback
pub type RefDrawPoly =
    Option<unsafe extern "C" fn(color: c_int, num_points: c_int, points: *mut f32)>;

extern "C" {
    // cm_*.c. A vec3_t is three floats; traces are trace_t, windings
    // winding_t, patch collides patchCollide_t and the map clipMap_t, whose
    // layouts qcommon::sys has. Handles are clipHandle_t (int).
    pub fn ref_CM_LoadMap(name: *const c_char, clientload: c_int, checksum: *mut c_int);
    pub fn ref_CM_ClearMap();
    pub fn ref_CM_InlineModel(index: c_int) -> c_int;
    pub fn ref_CM_TempBoxModel(mins: *const f32, maxs: *const f32, capsule: c_int) -> c_int;
    pub fn ref_CM_ModelBounds(model: c_int, mins: *mut f32, maxs: *mut f32);
    pub fn ref_CM_NumClusters() -> c_int;
    pub fn ref_CM_NumInlineModels() -> c_int;
    pub fn ref_CM_EntityString() -> *mut c_char;
    pub fn ref_CM_PointContents(p: *const f32, model: c_int) -> c_int;
    pub fn ref_CM_TransformedPointContents(
        p: *const f32,
        model: c_int,
        origin: *const f32,
        angles: *const f32,
    ) -> c_int;
    pub fn ref_CM_BoxTrace(
        results: *mut c_void,
        start: *const f32,
        end: *const f32,
        mins: *mut f32,
        maxs: *mut f32,
        model: c_int,
        brushmask: c_int,
        capsule: c_int,
    );
    pub fn ref_CM_TransformedBoxTrace(
        results: *mut c_void,
        start: *const f32,
        end: *const f32,
        mins: *mut f32,
        maxs: *mut f32,
        model: c_int,
        brushmask: c_int,
        origin: *const f32,
        angles: *const f32,
        capsule: c_int,
    );
    pub fn ref_CM_ClusterPVS(cluster: c_int) -> *mut u8;
    pub fn ref_CM_PointLeafnum(p: *const f32) -> c_int;
    pub fn ref_CM_BoxLeafnums(
        mins: *const f32,
        maxs: *const f32,
        list: *mut c_int,
        listsize: c_int,
        last_leaf: *mut c_int,
    ) -> c_int;
    pub fn ref_CM_BoxBrushes(
        mins: *const f32,
        maxs: *const f32,
        list: *mut *mut c_void,
        listsize: c_int,
    ) -> c_int;
    pub fn ref_CM_LeafCluster(leafnum: c_int) -> c_int;
    pub fn ref_CM_LeafArea(leafnum: c_int) -> c_int;
    pub fn ref_CM_AdjustAreaPortalState(area1: c_int, area2: c_int, open: c_int);
    pub fn ref_CM_AreasConnected(area1: c_int, area2: c_int) -> c_int;
    pub fn ref_CM_WriteAreaBits(buffer: *mut u8, area: c_int) -> c_int;
    pub fn ref_CM_DrawDebugSurface(draw_poly: RefDrawPoly);
    pub fn ref_CM_LumpChecksum(lump: *mut c_void) -> c_uint;
    pub fn ref_CM_Checksum(header: *mut c_void) -> c_uint;
    pub fn ref_CM_ClearLevelPatches();
    pub fn ref_CM_GeneratePatchCollide(
        width: c_int,
        height: c_int,
        points: *mut f32,
    ) -> *mut c_void;
    pub fn ref_SquareRootFloat(number: f32) -> f32;

    pub static mut ref_c_traces: c_int;
    pub static mut ref_c_brush_traces: c_int;
    pub static mut ref_c_patch_traces: c_int;
    pub static mut ref_c_pointcontents: c_int;
    pub static mut ref_c_totalPatchBlocks: c_int;
    pub static mut ref_cmod_base: *mut u8;

    // cm_polylib.c
    pub static mut ref_c_active_windings: c_int;
    pub static mut ref_c_peak_windings: c_int;
    pub static mut ref_c_winding_allocs: c_int;
    pub static mut ref_c_winding_points: c_int;
    pub static mut ref_c_removed: c_int;
    pub fn ref_AllocWinding(points: c_int) -> *mut c_void;
    pub fn ref_FreeWinding(w: *mut c_void);
    pub fn ref_RemoveColinearPoints(w: *mut c_void);
    pub fn ref_WindingPlane(w: *mut c_void, normal: *mut f32, dist: *mut f32);
    pub fn ref_WindingArea(w: *mut c_void) -> f32;
    pub fn ref_WindingBounds(w: *mut c_void, mins: *mut f32, maxs: *mut f32);
    pub fn ref_WindingCenter(w: *mut c_void, center: *mut f32);
    pub fn ref_BaseWindingForPlane(normal: *mut f32, dist: f32) -> *mut c_void;
    pub fn ref_CopyWinding(w: *mut c_void) -> *mut c_void;
    pub fn ref_ReverseWinding(w: *mut c_void) -> *mut c_void;
    pub fn ref_ClipWindingEpsilon(
        w: *mut c_void,
        normal: *mut f32,
        dist: f32,
        epsilon: f32,
        front: *mut *mut c_void,
        back: *mut *mut c_void,
    );
    pub fn ref_ChopWindingInPlace(w: *mut *mut c_void, normal: *mut f32, dist: f32, epsilon: f32);
    pub fn ref_ChopWinding(w: *mut c_void, normal: *mut f32, dist: f32) -> *mut c_void;
    pub fn ref_CheckWinding(w: *mut c_void);
    pub fn ref_WindingOnPlaneSide(w: *mut c_void, normal: *mut f32, dist: f32) -> c_int;
    pub fn ref_AddWindingToConvexHull(w: *mut c_void, hull: *mut *mut c_void, normal: *mut f32);

    // cm_ref.c and the shims for it
    pub fn ref_cm_state() -> *mut c_void;
    pub fn ref_cm_box_model() -> *mut c_void;
    pub fn ref_shim_hunk_clear();
    pub fn ref_shim_hunk_used() -> c_int;
    pub fn ref_CM_FloodAreaConnections();
    pub fn ref_CM_CheckFacetPlane(
        plane: *mut f32,
        start: *mut f32,
        end: *mut f32,
        enter_frac: *mut f32,
        leave_frac: *mut f32,
        hit: *mut c_int,
    ) -> c_int;
    pub fn ref_CM_TraceThroughSphere(
        tw: *mut c_void,
        origin: *mut f32,
        radius: f32,
        start: *mut f32,
        end: *mut f32,
    );
    pub fn ref_CM_TraceThroughVerticalCylinder(
        tw: *mut c_void,
        origin: *mut f32,
        radius: f32,
        halfheight: f32,
        start: *mut f32,
        end: *mut f32,
    );
    pub static mut ref_box_planes: *mut c_void;
    pub static mut ref_box_brush: *mut c_void;

    // vm_interpreted.c (vm_t and vmHeader_t as the port's sys has them)
    pub fn ref_VM_Indent(vm: *mut c_void) -> *mut c_char;
    pub fn ref_VM_StackTrace(vm: *mut c_void, program_counter: c_int, program_stack: c_int);
    pub fn ref_VM_PrepareInterpreter(vm: *mut c_void, header: *mut c_void);
    pub fn ref_VM_CallInterpreted(vm: *mut c_void, args: *mut c_int) -> c_int;
}
