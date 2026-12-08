/* The test side of the server comparison, names unchanged (no rename.h):
   what the engine (rust/qcommon) and both servers call that is neither
   qcommon nor the server: the platform, the client, the botlib and the game
   module. Everything is logged to one output buffer, so the C server and the
   Rust server can be run one after the other and their output compared.

   - The platform: Sys_Print appends to the buffer; Sys_SendPacket prints
     the packet; the clock is a value the test sets (sup_msec); Sys_LoadDll
     hands out the fake game module below when sup_native_game is set;
     Sys_IsLANAddress is a fixed rule (loopback, 10/8, 192.168/16, 127/8).
   - Errors: Com_Error (qcommon's) ends in CL_FlushMemory for ERR_DROP and in
     Sys_Error for ERR_FATAL; both call the test's sup_on_error hook, which
     longjmps back to the test (qcommon::abortframe).
   - The botlib: GetBotLibAPI (the Rust server's) and ref_GetBotLibAPI (the
     C server's, through rename.h) keep a copy of the import table they are
     given and return a fake export table whose every function logs its
     slot and arguments (fakebot.h) and returns a fixed value.
   - The game module: a vmMain (fake_vmMain) that logs each call, locates
     its entities (sup_gentities, sup_gameclients) on GAME_INIT through the
     syscall it was given, and answers GAME_CLIENT_CONNECT and
     GAME_CONSOLE_COMMAND with what the test set.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#include <arpa/inet.h>
#include <dirent.h>
#include <math.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include "server/server.h"
#include "game/botlib.h"

/* ---- the output buffer ---- */

static char *sup_out;
static int sup_len, sup_cap;

void sup_append_n( const char *s, int n ) {
	if ( sup_len + n + 1 > sup_cap ) {
		sup_cap = ( sup_len + n + 1 ) * 2 + 4096;
		sup_out = realloc( sup_out, sup_cap );
	}
	memcpy( sup_out + sup_len, s, n );
	sup_len += n;
	sup_out[sup_len] = 0;
}

void sup_append( const char *s ) {
	sup_append_n( s, strlen( s ) );
}

static void sup_printf( const char *fmt, ... ) {
	char buf[4096];
	va_list ap;
	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	sup_append( buf );
}

int sup_output_length( void ) {
	return sup_len;
}

/* Copies the output (up to size bytes) and empties it; returns its length */
int sup_take_output( char *buf, int size ) {
	int n = sup_len < size ? sup_len : size;
	if ( n > 0 ) {
		memcpy( buf, sup_out, n );
	}
	sup_len = 0;
	return n;
}

/* ---- errors ---- */

void ( *sup_on_error )( void );
extern char com_errorMessage[];

static void sup_error( const char *what ) {
	sup_printf( "[%s: %s]\n", what, com_errorMessage );
	if ( sup_on_error ) {
		com_errorEntered = 0;
		sup_on_error();
	}
	fprintf( stderr, "%s outside a test frame: %s\n", what, com_errorMessage );
	abort();
}

/* ---- the platform ---- */

int sup_msec;
int sup_check_cd = 1;

void Sys_Print( const char *msg ) {
	sup_append( msg );
}

void QDECL Sys_Error( const char *error, ... ) {
	char buf[4096];
	va_list ap;
	va_start( ap, error );
	vsnprintf( buf, sizeof( buf ), error, ap );
	va_end( ap );
	sup_printf( "[Sys_Error %s]\n", buf );
	sup_error( "fatal" );
}

void Sys_Quit( void ) {
	sup_append( "[Sys_Quit]\n" );
	abort();
}

int Sys_Milliseconds( void ) {
	return sup_msec;
}

sysEvent_t Sys_GetEvent( void ) {
	sysEvent_t ev;
	memset( &ev, 0, sizeof( ev ) );
	ev.evTime = sup_msec;
	return ev;
}

void Sys_Init( void ) { }
void Sys_ShowConsole( int level, qboolean quitOnClose ) { }

void Sys_SendPacket( int length, const void *data, netadr_t to ) {
	int i;
	sup_printf( "[packet %d to %d %d.%d.%d.%d:%d]", length, to.type,
		to.ip[0], to.ip[1], to.ip[2], to.ip[3], to.port );
	for ( i = 0; i < length; i++ ) {
		sup_printf( " %02x", ( (const unsigned char *)data )[i] );
	}
	sup_append( "\n" );
}

/* inet_aton, and the id servers' names when sup_resolve is set */
int sup_resolve;

qboolean Sys_StringToAdr( const char *s, netadr_t *a ) {
	struct in_addr in;
	memset( a, 0, sizeof( *a ) );
	if ( sup_resolve && !strcmp( s, AUTHORIZE_SERVER_NAME ) ) {
		s = "192.246.40.56";
	} else if ( sup_resolve && !strcmp( s, MASTER_SERVER_NAME ) ) {
		s = "192.246.40.37";
	}
	if ( !inet_aton( s, &in ) ) {
		return qfalse;
	}
	a->type = NA_IP;
	memcpy( a->ip, &in.s_addr, 4 );
	return qtrue;
}

qboolean Sys_IsLANAddress( netadr_t adr ) {
	if ( adr.type == NA_LOOPBACK ) {
		return qtrue;
	}
	if ( adr.type != NA_IP ) {
		return qfalse;
	}
	return adr.ip[0] == 10 || adr.ip[0] == 127 || ( adr.ip[0] == 192 && adr.ip[1] == 168 );
}

qboolean Sys_CheckCD( void ) {
	sup_append( "[Sys_CheckCD]\n" );
	return sup_check_cd;
}

void Sys_SnapVector( float *v ) {
	sup_printf( "[Sys_SnapVector %08x %08x %08x]\n", *(unsigned *)&v[0], *(unsigned *)&v[1], *(unsigned *)&v[2] );
	v[0] = rint( v[0] );
	v[1] = rint( v[1] );
	v[2] = rint( v[2] );
}

void NET_Sleep( int msec ) {
	sup_printf( "[NET_Sleep %d]\n", msec );
}

/* The real Sys_ListFiles (unix_shared.c), with the result sorted, as
   rust/q3ref's shim.c has it */
#define SUP_MAX_FOUND_FILES 0x1000

static int sup_cmp( const void *a, const void *b ) {
	return strcmp( *(char **)a, *(char **)b );
}

static void sup_ListFilteredFiles( const char *basedir, char *subdirs, char *filter, char **list, int *numfiles ) {
	char search[MAX_OSPATH], newsubdirs[MAX_OSPATH];
	char filename[MAX_OSPATH];
	DIR *fdir;
	struct dirent *d;
	struct stat st;

	if ( *numfiles >= SUP_MAX_FOUND_FILES - 1 ) {
		return;
	}
	if ( strlen( subdirs ) ) {
		Com_sprintf( search, sizeof( search ), "%s/%s", basedir, subdirs );
	} else {
		Com_sprintf( search, sizeof( search ), "%s", basedir );
	}
	if ( ( fdir = opendir( search ) ) == NULL ) {
		return;
	}
	while ( ( d = readdir( fdir ) ) != NULL ) {
		Com_sprintf( filename, sizeof( filename ), "%s/%s", search, d->d_name );
		if ( stat( filename, &st ) == -1 )
			continue;
		if ( st.st_mode & S_IFDIR ) {
			if ( Q_stricmp( d->d_name, "." ) && Q_stricmp( d->d_name, ".." ) ) {
				if ( strlen( subdirs ) ) {
					Com_sprintf( newsubdirs, sizeof( newsubdirs ), "%s/%s", subdirs, d->d_name );
				} else {
					Com_sprintf( newsubdirs, sizeof( newsubdirs ), "%s", d->d_name );
				}
				sup_ListFilteredFiles( basedir, newsubdirs, filter, list, numfiles );
			}
		}
		if ( *numfiles >= SUP_MAX_FOUND_FILES - 1 ) {
			break;
		}
		Com_sprintf( filename, sizeof( filename ), "%s/%s", subdirs, d->d_name );
		if ( !Com_FilterPath( filter, filename, qfalse ) )
			continue;
		list[*numfiles] = CopyString( filename );
		( *numfiles )++;
	}
	closedir( fdir );
}

char **Sys_ListFiles( const char *directory, const char *extension, char *filter, int *numfiles, qboolean wantsubs ) {
	struct dirent *d;
	DIR *fdir;
	qboolean dironly = wantsubs;
	char search[MAX_OSPATH];
	int nfiles;
	char **listCopy;
	char *list[SUP_MAX_FOUND_FILES];
	int i;
	struct stat st;

	if ( filter ) {
		nfiles = 0;
		sup_ListFilteredFiles( directory, "", filter, list, &nfiles );
		list[nfiles] = 0;
		*numfiles = nfiles;
		if ( !nfiles )
			return NULL;
		qsort( list, nfiles, sizeof( list[0] ), sup_cmp );
		listCopy = Z_Malloc( ( nfiles + 1 ) * sizeof( *listCopy ) );
		for ( i = 0; i < nfiles; i++ ) {
			listCopy[i] = list[i];
		}
		listCopy[i] = NULL;
		return listCopy;
	}

	if ( !extension )
		extension = "";
	if ( extension[0] == '/' && extension[1] == 0 ) {
		extension = "";
		dironly = qtrue;
	}

	nfiles = 0;
	if ( ( fdir = opendir( directory ) ) == NULL ) {
		*numfiles = 0;
		return NULL;
	}
	while ( ( d = readdir( fdir ) ) != NULL ) {
		Com_sprintf( search, sizeof( search ), "%s/%s", directory, d->d_name );
		if ( stat( search, &st ) == -1 )
			continue;
		if ( ( dironly && !( st.st_mode & S_IFDIR ) ) || ( !dironly && ( st.st_mode & S_IFDIR ) ) )
			continue;
		if ( *extension ) {
			if ( strlen( d->d_name ) < strlen( extension ) ||
				Q_stricmp( d->d_name + strlen( d->d_name ) - strlen( extension ), extension ) ) {
				continue;
			}
		}
		if ( nfiles == SUP_MAX_FOUND_FILES - 1 )
			break;
		list[nfiles] = CopyString( d->d_name );
		nfiles++;
	}
	list[nfiles] = 0;
	closedir( fdir );

	*numfiles = nfiles;
	if ( !nfiles ) {
		return NULL;
	}
	qsort( list, nfiles, sizeof( list[0] ), sup_cmp );
	listCopy = Z_Malloc( ( nfiles + 1 ) * sizeof( *listCopy ) );
	for ( i = 0; i < nfiles; i++ ) {
		listCopy[i] = list[i];
	}
	listCopy[i] = NULL;
	return listCopy;
}

void Sys_FreeFileList( char **list ) {
	int i;
	if ( !list ) {
		return;
	}
	for ( i = 0; list[i]; i++ ) {
		Z_Free( list[i] );
	}
	Z_Free( list );
}

void Sys_Mkdir( const char *path ) {
	mkdir( path, 0777 );
}

char *Sys_DefaultCDPath( void ) { return ""; }
char *Sys_DefaultInstallPath( void ) { return ""; }
char *Sys_DefaultHomePath( void ) { return ""; }

void Sys_BeginStreamedFile( fileHandle_t f, int readAhead ) { }
void Sys_EndStreamedFile( fileHandle_t f ) { }
int Sys_StreamedRead( void *buffer, int size, int count, fileHandle_t f ) {
	return FS_Read( buffer, size * count, f );
}
void Sys_StreamSeek( fileHandle_t f, int offset, int origin ) {
	FS_Seek( f, offset, origin );
}

/* ---- the game module ---- */

#define SUP_GENT_EXTRA 24
#define SUP_CLIENT_EXTRA 12
#define SUP_GENT_SIZE ( sizeof( sharedEntity_t ) + SUP_GENT_EXTRA )
#define SUP_CLIENT_SIZE ( sizeof( playerState_t ) + SUP_CLIENT_EXTRA )

/* the game's entities and clients, with private data after the shared
   part as a real game has */
unsigned char sup_gentities[MAX_GENTITIES * SUP_GENT_SIZE];
unsigned char sup_gameclients[MAX_CLIENTS * SUP_CLIENT_SIZE];
int sup_num_gentities = 64;
const int sup_gent_size = SUP_GENT_SIZE;
const int sup_client_size = SUP_CLIENT_SIZE;

/* what GAME_CLIENT_CONNECT returns per client (NULL: accept) */
const char *sup_deny[MAX_CLIENTS];
intptr_t sup_console_command_ret;
/* when set, every vmMain call is logged with the console arguments too */
int sup_native_game;

static intptr_t ( QDECL *sup_syscall )( intptr_t, ... );

static intptr_t fake_vmMain( int command, int a0, int a1, int a2, int a3, int a4, int a5, int a6, int a7,
	int a8, int a9, int a10, int a11 ) {
	/* only the arguments the call has (VM_Call passes the rest unset) */
	switch ( command ) {
	case GAME_INIT:
	case GAME_CLIENT_CONNECT:
		sup_printf( "[game %d %d %d %d]\n", command, a0, a1, a2 );
		break;
	case GAME_CONSOLE_COMMAND:
		sup_printf( "[game %d]\n", command );
		break;
	default:
		sup_printf( "[game %d %d]\n", command, a0 );
		break;
	}
	switch ( command ) {
	case GAME_INIT:
		if ( sup_syscall ) {
			sup_syscall( G_LOCATE_GAME_DATA, (intptr_t)sup_gentities, sup_num_gentities, (intptr_t)SUP_GENT_SIZE,
				(intptr_t)sup_gameclients, (intptr_t)SUP_CLIENT_SIZE );
		}
		return 0;
	case GAME_CLIENT_CONNECT:
		if ( a0 >= 0 && a0 < MAX_CLIENTS ) {
			return (intptr_t)sup_deny[a0];
		}
		return 0;
	case GAME_CONSOLE_COMMAND:
		return sup_console_command_ret;
	}
	return 0;
}

intptr_t ( *sup_vmMain( void ) )( int, ... ) {
	return (intptr_t( * )( int, ... ))fake_vmMain;
}

void sup_set_game_syscall( intptr_t ( QDECL *syscall )( intptr_t, ... ) ) {
	sup_syscall = syscall;
}

void *Sys_LoadDll( const char *name, char *fqpath, intptr_t ( **entryPoint )( int, ... ),
	intptr_t ( *systemcalls )( intptr_t, ... ) ) {
	sup_printf( "[Sys_LoadDll %s]\n", name );
	if ( !sup_native_game ) {
		return NULL;
	}
	*entryPoint = sup_vmMain();
	sup_syscall = systemcalls;
	strcpy( fqpath, name );
	return (void *)sup_gentities;
}

void Sys_UnloadDll( void *dllHandle ) {
	sup_append( "[Sys_UnloadDll]\n" );
}

/* ---- the client (null_client.c's part, and what common.c calls) ---- */

const int Q3_DEDICATED_BUILD = 0;
char cl_cdkey[34] = "                                ";

void CL_ConsolePrint( char *txt ) { }
void CL_MapLoading( void ) { sup_append( "[CL_MapLoading]\n" ); }
void CL_ShutdownAll( void ) { sup_append( "[CL_ShutdownAll]\n" ); }
void CL_Disconnect( qboolean showMainMenu ) { sup_printf( "[CL_Disconnect %d]\n", showMainMenu ); }
void CL_FlushMemory( void ) { sup_error( "drop" ); }
void CL_Shutdown( void ) { sup_append( "[CL_Shutdown]\n" ); }
void CL_CDDialog( void ) { sup_append( "[CL_CDDialog]\n" ); }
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
qboolean CL_GameCommand( void ) { return qfalse; }
void CL_ForwardCommandToServer( const char *string ) {
	sup_printf( "[CL_ForwardCommandToServer %s]\n", string );
}
void S_ClearSoundBuffer( void ) { }
qboolean UI_GameCommand( void ) { return qfalse; }

/* the platform's (linux_common.c's C path) */
void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}
void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

/* ---- the botlib ---- */

#include "fakebot.h"

botlib_import_t sup_import_rust, sup_import_c;
int sup_import_rust_set, sup_import_c_set;
int sup_botlib_version;
static botlib_export_t fake_export;
botlib_export_t *sup_fake_export = &fake_export;

static const char *fake_names[FAKEBOT_SLOTS];
static const char *fake_sigs[FAKEBOT_SLOTS];

/* the fakes' arguments, as the callee sees them on x86-64 System V: six
   general registers, eight vector registers (a float is the low 32 bits),
   then the stack; the signature says which are which */
static intptr_t fake_log( int slot, intptr_t *g, float *x, intptr_t *s ) {
	const char *sig = fake_sigs[slot];
	int gi = 0, xi = 0, si = 0;
	const char *p;

	sup_printf( "[bot %s", fake_names[slot] );
	for ( p = sig + 1; *p; p++ ) {
		intptr_t v;
		if ( *p == 'f' ) {
			float f = x[xi++];
			sup_printf( " f%08x", *(unsigned *)&f );
			continue;
		}
		v = gi < 6 ? g[gi++] : s[si++];
		if ( *p == 'i' ) {
			sup_printf( " %d", (int)v );
		} else {
			sup_printf( " %lx", (long)v );
		}
	}
	sup_append( "]\n" );
	return 1000 + slot;
}

#define FAKE_PARAMS intptr_t g0, intptr_t g1, intptr_t g2, intptr_t g3, intptr_t g4, intptr_t g5, \
	float x0, float x1, float x2, float x3, float x4, float x5, float x6, float x7, \
	intptr_t s0, intptr_t s1, intptr_t s2, intptr_t s3, intptr_t s4, intptr_t s5, intptr_t s6, intptr_t s7
#define FAKE_BODY( n ) \
	intptr_t g[6] = { g0, g1, g2, g3, g4, g5 }; \
	float x[8] = { x0, x1, x2, x3, x4, x5, x6, x7 }; \
	intptr_t s[8] = { s0, s1, s2, s3, s4, s5, s6, s7 }; \
	intptr_t r = fake_log( n, g, x, s );

#define X( n, path, sig ) \
	static intptr_t fake_i_##n( FAKE_PARAMS ) { FAKE_BODY( n ) return r; } \
	static float fake_f_##n( FAKE_PARAMS ) { FAKE_BODY( n ) return (float)r + 0.25f; }
FAKEBOT_TABLE
#undef X

static void fake_export_init( void ) {
#define X( n, path, sig ) \
	fake_names[n] = #path; \
	fake_sigs[n] = sig; \
	*(void **)&fake_export.path = sig[0] == 'f' ? (void *)fake_f_##n : (void *)fake_i_##n;
	FAKEBOT_TABLE
#undef X
}

botlib_export_t *GetBotLibAPI( int apiVersion, botlib_import_t *import ) {
	sup_printf( "[GetBotLibAPI %d rust]\n", apiVersion );
	fake_export_init();
	sup_import_rust = *import;
	sup_import_rust_set = 1;
	return sup_fake_export;
}

botlib_export_t *ref_GetBotLibAPI( int apiVersion, botlib_import_t *import ) {
	sup_printf( "[GetBotLibAPI %d c]\n", apiVersion );
	fake_export_init();
	sup_import_c = *import;
	sup_import_c_set = 1;
	return sup_fake_export;
}

void sup_fake_export_init( void ) {
	fake_export_init();
}

/* calling the import table's variadic Print from Rust */
void sup_call_print( botlib_import_t *import, int type, const char *fmt, const char *s, int i, double d ) {
	import->Print( type, (char *)fmt, s, i, d );
}

/* a debug-polygon drawer for BotDrawDebugPolygons */
void sup_draw_poly( int color, int numPoints, float *points ) {
	int i;
	sup_printf( "[poly %d %d", color, numPoints );
	for ( i = 0; i < numPoints * 3; i++ ) {
		sup_printf( " %08x", *(unsigned *)&points[i] );
	}
	sup_append( "]\n" );
}
