/* C the port's side of a test binary uses, compiled without rename.h: the
   platform calls net_chan.c, vm.c and files.c make, as rust_Sys_* (the
   same code the reference gets as cref_* through cref_stubs.c and as
   ref_* through shim.c), which q3ref's Rust test host (host.rs) calls; and
   the setup of the port's memory and state. Everything else qcommon calls
   upward is host.rs's. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "q_shared.h"
#include "qcommon.h"

#define Sys_ListFiles rust_Sys_ListFiles
#define Sys_FreeFileList rust_Sys_FreeFileList
#include "listfiles.c"
#undef Sys_ListFiles
#undef Sys_FreeFileList

/* common.c reads it (the client's, 32 spaces) */
char cl_cdkey[34] = "                                ";

/* The port's zones and hunk, set up once before the tests run (q3ref's
   lib.rs calls this from .init_array), and its developer, running and
   fully-initialised state, kept as the reference's shim keeps its own */
void Com_InitMemoryForTests( int zone, int smallZone, int hunk );
void Hunk_ClearForTests( void );

extern qboolean com_fullyInitialized;

static cvar_t developer, cl_running, sv_running;

void ref_rust_side_init( void ) {
	Com_InitMemoryForTests( 64 << 20, 4 << 20, 512 << 20 );
	developer.integer = 1;
	com_developer = &developer;
	com_cl_running = &cl_running;
	com_sv_running = &sv_running;
}

void ref_rust_hunk_clear( void ) {
	Hunk_ClearForTests();
}

void ref_rust_set_running( int cl, int sv ) {
	cl_running.integer = cl;
	sv_running.integer = sv;
}

void ref_rust_set_fully_initialized( int on ) {
	com_fullyInitialized = on;
}

#define Sys_SendPacket rust_Sys_SendPacket
#define Sys_StringToAdr rust_Sys_StringToAdr
#define Sys_LoadDll rust_Sys_LoadDll
#define Sys_UnloadDll rust_Sys_UnloadDll
#include "platform_stubs.h"
