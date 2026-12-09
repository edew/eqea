/* The rest of the engine for the reference's common.c, net_chan.c and
   vm.c, compiled with crename.h: every name here is cref_*. Printing goes
   to the test output, as the port's does through q3ref's test host (host.rs). */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "q_shared.h"
#include "qcommon.h"
#include "platform_stubs.h"

void Sys_Print( const char *msg ) {
	ref_shim_append( msg );
}

int Sys_Milliseconds( void ) {
	return 0;
}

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

void Sys_Quit( void ) { abort(); }
void Sys_Init( void ) { }
void Sys_ShowConsole( int level, qboolean quitOnClose ) { }
sysEvent_t Sys_GetEvent( void ) {
	sysEvent_t ev;
	memset( &ev, 0, sizeof( ev ) );
	return ev;
}

void CL_ConsolePrint( char *txt ) { }
void CL_Disconnect( qboolean showMainMenu ) { die(); }
void CL_FlushMemory( void ) { die(); }
void CL_Shutdown( void ) { }
void CL_CDDialog( void ) { die(); }
qboolean CL_CDKeyValidate( const char *key, const char *checksum ) { return qtrue; }
void CL_Init( void ) { }
void CL_Frame( int msec ) { }
void CL_KeyEvent( int key, qboolean down, unsigned time ) { }
void CL_CharEvent( int key ) { }
void CL_MouseEvent( int dx, int dy, int time ) { }
void CL_JoystickEvent( int axis, int value, int time ) { }
void CL_PacketEvent( netadr_t from, msg_t *msg ) { }
void CL_InitKeyCommands( void ) { }
void CL_StartHunkUsers( void ) { }
void CL_ShutdownCGame( void ) { }
void CL_ShutdownUI( void ) { }
void CIN_CloseAllVideos( void ) { }
qboolean UI_usesUniqueCDKey( void ) { return qfalse; }
void Key_WriteBindings( fileHandle_t f ) { }

void SV_Shutdown( char *finalmsg ) { die(); }
void SV_Init( void ) { }
void SV_Frame( int msec ) { }
void SV_PacketEvent( netadr_t from, msg_t *msg ) { }
void SV_ShutdownGameProgs( void ) { }
