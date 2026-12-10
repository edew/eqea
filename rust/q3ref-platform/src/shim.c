/* The engine functions the platform layer calls, for the test binaries:
   one copy, unrenamed, shared by the C reference (ref_*) and the Rust port.
   Everything they print and every call that matters goes to one output
   buffer, which the tests read with plt_take_output and compare.

   The client and input functions unix_main.c and linux_signals.c call
   (CL_Shutdown, IN_*, Sys_SendKeyEvents, GLimp_Shutdown) are not here:
   each test binary has them, from q3null or q3sdl, or its own logging ones
   (not weak ones here: an archive member with a weak definition stops the
   linker pulling the Rust crate's member with the real one).

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#define _GNU_SOURCE
#include <fnmatch.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "q_shared.h"
#include "qcommon.h"

/* ---- output ------------------------------------------------------------ */

static char out[1 << 20];
static int outlen;

void plt_out_append( const char *s, int n ) {
	if ( n > (int)sizeof( out ) - 1 - outlen ) {
		n = sizeof( out ) - 1 - outlen;
	}
	memcpy( out + outlen, s, n );
	outlen += n;
	out[outlen] = 0;
}

static void out_vprintf( const char *fmt, va_list ap ) {
	char buf[16384];
	int n = vsnprintf( buf, sizeof( buf ), fmt, ap );
	if ( n > (int)sizeof( buf ) - 1 ) {
		n = sizeof( buf ) - 1;
	}
	if ( n > 0 ) {
		plt_out_append( buf, n );
	}
}

void plt_printf( const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	out_vprintf( fmt, ap );
	va_end( ap );
}

int plt_output_length( void ) {
	return outlen;
}

/* Copies what has been printed since the last call (NUL-terminated,
   truncated to size) and clears it; returns its length. */
int plt_take_output( char *buf, int size ) {
	int n = outlen < size - 1 ? outlen : size - 1;
	memcpy( buf, out, n );
	buf[n] = 0;
	outlen = 0;
	return n;
}

/* Writes the output so far to fd 1 (for child processes that exit) */
void plt_flush_output( void ) {
	int done = 0;
	fflush( stdout );
	while ( done < outlen ) {
		int n = write( 1, out + done, outlen - done );
		if ( n <= 0 ) {
			break;
		}
		done += n;
	}
	outlen = 0;
}

/* ---- common.c ---------------------------------------------------------- */

void QDECL Com_Printf( const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	out_vprintf( fmt, ap );
	va_end( ap );
}

void QDECL Com_DPrintf( const char *fmt, ... ) {
	va_list ap;
	plt_out_append( "[D]", 3 );
	va_start( ap, fmt );
	out_vprintf( fmt, ap );
	va_end( ap );
}

/* Prints the message after what has been printed, writes it all to fd 1
   and exits 70: tests reach it only in child processes. */
void QDECL Com_Error( int level, const char *fmt, ... ) {
	va_list ap;
	plt_printf( "Com_Error(%d): ", level );
	va_start( ap, fmt );
	out_vprintf( fmt, ap );
	va_end( ap );
	plt_flush_output();
	_exit( 70 );
}

/* What the Rust code calls (q3shared's com_printf!, com_dprintf! and
   com_error!, which format at the call site): the same, the message
   formatted. */
__attribute__((weak)) void Com_PrintString( const char *msg ) {
	Com_Printf( "%s", msg );
}

__attribute__((weak)) void Com_DPrintString( const char *msg ) {
	Com_DPrintf( "%s", msg );
}

__attribute__((weak)) void Com_ErrorString( int level, const char *msg ) {
	Com_Error( level, "%s", msg );
}

void Com_Init( char *commandLine ) {
	plt_printf( "Com_Init(%s)\n", commandLine );
}

/* Com_Frame exits the process (status 0, output written to fd 1) after
   plt_frames frames */
int plt_frames = 3;

void Com_Frame( void ) {
	plt_printf( "Com_Frame\n" );
	if ( --plt_frames <= 0 ) {
		plt_flush_output();
		_exit( 0 );
	}
}

/* Com_Filter, as glob matching ('*' crosses '/'), after Com_FilterPath's
   separator normalisation: both sides of a test share it */
int Com_FilterPath( char *filter, char *name, int casesensitive ) {
	int i;
	char new_filter[MAX_QPATH];
	char new_name[MAX_QPATH];

	for ( i = 0; i < MAX_QPATH - 1 && filter[i]; i++ ) {
		if ( filter[i] == '\\' || filter[i] == ':' ) {
			new_filter[i] = '/';
		} else {
			new_filter[i] = filter[i];
		}
	}
	new_filter[i] = '\0';
	for ( i = 0; i < MAX_QPATH - 1 && name[i]; i++ ) {
		if ( name[i] == '\\' || name[i] == ':' ) {
			new_name[i] = '/';
		} else {
			new_name[i] = name[i];
		}
	}
	new_name[i] = '\0';
	return fnmatch( new_filter, new_name, casesensitive ? 0 : FNM_CASEFOLD ) == 0;
}

int plt_zfree_count;

void *Z_Malloc( int size ) {
	return calloc( 1, size > 0 ? size : 1 );
}

void Z_Free( void *ptr ) {
	plt_zfree_count++;
	free( ptr );
}

char *CopyString( const char *in ) {
	char *out = Z_Malloc( strlen( in ) + 1 );
	strcpy( out, in );
	return out;
}

/* as common.c */
void Field_Clear( field_t *edit ) {
	memset( edit->buffer, 0, MAX_EDIT_LINE );
	edit->cursor = 0;
	edit->scroll = 0;
}

/* Not common.c's (that needs the command and cvar tables): a fixed rewrite
   both sides get, with the leading '\' the console code strips */
void Field_CompleteCommand( field_t *edit ) {
	char buf[MAX_EDIT_LINE];
	plt_printf( "[complete %s]", edit->buffer );
	if ( !edit->buffer[0] ) {
		return;
	}
	Com_sprintf( buf, sizeof( buf ), "\\%s ", edit->buffer );
	Q_strncpyz( edit->buffer, buf, sizeof( edit->buffer ) );
	edit->cursor = 0;
}

cvar_t *com_dedicated;

/* ---- cvar.c, cmd.c ----------------------------------------------------- */

static cvar_t *cvars;

static cvar_t *find_cvar( const char *name ) {
	cvar_t *v;
	for ( v = cvars; v; v = v->next ) {
		if ( !Q_stricmp( v->name, name ) ) {
			return v;
		}
	}
	return NULL;
}

static void set_value( cvar_t *v, const char *value ) {
	free( v->string );
	v->string = strdup( value );
	v->value = atof( value );
	v->integer = atoi( value );
	v->modified = qtrue;
	v->modificationCount++;
}

static cvar_t *make_cvar( const char *name, const char *value, int flags ) {
	cvar_t *v = find_cvar( name );
	if ( v ) {
		v->flags |= flags;
		return v;
	}
	v = calloc( 1, sizeof( *v ) );
	v->name = strdup( name );
	v->resetString = strdup( value );
	v->flags = flags;
	set_value( v, value );
	v->next = cvars;
	cvars = v;
	return v;
}

cvar_t *Cvar_Get( const char *var_name, const char *value, int flags ) {
	plt_printf( "[Cvar_Get %s %s %d]", var_name, value, flags );
	return make_cvar( var_name, value, flags );
}

void Cvar_Set( const char *var_name, const char *value ) {
	cvar_t *v;
	plt_printf( "[Cvar_Set %s %s]", var_name, value );
	v = find_cvar( var_name );
	if ( !v ) {
		make_cvar( var_name, value, 0 );
		return;
	}
	set_value( v, value );
}

/* as cvar.c's, without the print */
void Cvar_SetValue( const char *var_name, float value ) {
	char val[32];
	if ( value == (int)value ) {
		Com_sprintf( val, sizeof( val ), "%i", (int)value );
	} else {
		Com_sprintf( val, sizeof( val ), "%f", value );
	}
	Cvar_Set( var_name, val );
}

char *Cvar_VariableString( const char *var_name ) {
	cvar_t *v = find_cvar( var_name );
	return v ? v->string : "";
}

float Cvar_VariableValue( const char *var_name ) {
	cvar_t *v = find_cvar( var_name );
	return v ? v->value : 0;
}

/* Sets a cvar without printing (test set-up); creates it if needed */
cvar_t *plt_cvar( const char *name, const char *value ) {
	cvar_t *v = find_cvar( name );
	if ( !v ) {
		return make_cvar( name, value, 0 );
	}
	set_value( v, value );
	return v;
}

void Cmd_AddCommand( const char *cmd_name, xcommand_t function ) {
	plt_printf( "[Cmd_AddCommand %s]", cmd_name );
}

void Cbuf_ExecuteText( int exec_when, const char *text ) {
	plt_printf( "[Cbuf_ExecuteText %d %s]", exec_when, text );
}

/* ---- files.c ----------------------------------------------------------- */

int FS_Read( void *buffer, int len, fileHandle_t f ) {
	plt_printf( "[FS_Read %d %d]", len, f );
	return len;
}

int FS_Seek( fileHandle_t f, long offset, int origin ) {
	plt_printf( "[FS_Seek %d %ld %d]", f, offset, origin );
	return 0;
}

/* as files.c's, with fs_gamedir "baseq3" */
char *FS_BuildOSPath( const char *base, const char *game, const char *qpath ) {
	char temp[MAX_OSPATH];
	static char ospath[2][MAX_OSPATH];
	static int toggle;
	char *s;

	toggle ^= 1;
	if ( !game || !game[0] ) {
		game = "baseq3";
	}
	Com_sprintf( temp, sizeof( temp ), "/%s/%s", game, qpath );
	for ( s = temp; *s; s++ ) {
		if ( *s == '/' || *s == '\\' ) {
			*s = '/';
		}
	}
	Com_sprintf( ospath[toggle], sizeof( ospath[0] ), "%s%s", base, temp );
	return ospath[toggle];
}

/* ---- msg.c, net_chan.c ------------------------------------------------- */

void MSG_Init( msg_t *buf, byte *data, int length ) {
	memset( buf, 0, sizeof( *buf ) );
	buf->data = data;
	buf->maxsize = length;
}

/* as net_chan.c's */
const char *NET_AdrToString( netadr_t a ) {
	static char s[64];

	if ( a.type == NA_LOOPBACK ) {
		Com_sprintf( s, sizeof( s ), "loopback" );
	} else if ( a.type == NA_BOT ) {
		Com_sprintf( s, sizeof( s ), "bot" );
	} else if ( a.type == NA_IP ) {
		Com_sprintf( s, sizeof( s ), "%i.%i.%i.%i:%hu", a.ip[0], a.ip[1], a.ip[2], a.ip[3],
			(unsigned short)( ( a.port >> 8 ) | ( a.port << 8 ) ) );
	} else {
		Com_sprintf( s, sizeof( s ), "%02x%02x%02x%02x.%02x%02x%02x%02x%02x%02x:%hu", a.ipx[0], a.ipx[1],
			a.ipx[2], a.ipx[3], a.ipx[4], a.ipx[5], a.ipx[6], a.ipx[7], a.ipx[8], a.ipx[9],
			(unsigned short)( ( a.port >> 8 ) | ( a.port << 8 ) ) );
	}
	return s;
}

