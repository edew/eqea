/* What the Rust side of a test binary needs from the platform, the client
   and the server, compiled without rename.h: these names are the port's.
   As in unix_main.c for the stream calls. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "q_shared.h"
#include "qcommon.h"

#include "listfiles.c"

void Sys_BeginStreamedFile( fileHandle_t f, int readAhead ) { }
void Sys_EndStreamedFile( fileHandle_t f ) { }
int Sys_StreamedRead( void *buffer, int size, int count, fileHandle_t f ) {
	return FS_Read( buffer, size * count, f );
}
void Sys_StreamSeek( fileHandle_t f, int offset, int origin ) {
	FS_Seek( f, offset, origin );
}

/* common.c is the port's: run as the client, printing to the buffer the
   reference's Com_Printf prints to */
const int Q3_DEDICATED_BUILD = 0;
char cl_cdkey[34] = "                                ";

void ref_shim_append( const char *msg );

void Sys_Print( const char *msg ) {
	ref_shim_append( msg );
}

void CL_ConsolePrint( char *txt ) {
}

int Sys_Milliseconds( void ) {
	return 0;
}

/* The reference's Com_Error prints the message to stderr and aborts; the
   port's Com_Error reaches one of these with the message formatted */
extern char com_errorMessage[];

static void die( void ) {
	fputs( com_errorMessage, stderr );
	abort();
}

void QDECL Sys_Error( const char *error, ... ) {
	va_list ap;
	va_start( ap, error );
	vfprintf( stderr, error, ap );
	va_end( ap );
	abort();
}

void SV_Shutdown( char *finalmsg ) { die(); }
void CL_Disconnect( qboolean showMainMenu ) { die(); }
void CL_FlushMemory( void ) { die(); }
void CL_Shutdown( void ) { }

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

#include "platform_stubs.h"

/* Hunk_Clear's module shutdowns */
void CL_ShutdownCGame( void ) { }
void CL_ShutdownUI( void ) { }
void SV_ShutdownGameProgs( void ) { }
void CIN_CloseAllVideos( void ) { }

/* Com_Error's ERR_NEED_CD and the CD key reads */
void CL_CDDialog( void ) { die(); }
qboolean CL_CDKeyValidate( const char *key, const char *checksum ) { return qtrue; }
