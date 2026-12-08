/* What the reference files need from the rest of the engine. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "q_shared.h"
#include "qcommon.h"
#include "vm_local.h"

void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}

size_t ref_sizeof_huffman_t( void ) {
	return sizeof( huffman_t );
}

size_t ref_sizeof_node_t( void ) {
	return sizeof( node_t );
}

/* Shared by the C reference and the Rust port in a test binary; neither is
   renamed. Tests keep both off the error paths, so Com_Error aborts. */
/* msg.c dereferences it unchecked; integer 0 prints nothing */
static cvar_t shownet;
cvar_t *cl_shownet = &shownet;

/* Console output goes to a buffer the tests read with ref_shim_take_output,
   so the C and the Rust can be compared on what they print. */
static char out[1 << 20];
static int outlen;

static void out_append( const char *fmt, va_list ap ) {
	int n = vsnprintf( out + outlen, sizeof( out ) - outlen, fmt, ap );
	if ( n > 0 ) {
		outlen += n;
		if ( outlen > (int)sizeof( out ) - 1 ) {
			outlen = sizeof( out ) - 1;
		}
	}
}

void QDECL Com_Printf( const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	out_append( fmt, ap );
	va_end( ap );
}

/* As common.c's with developer 1; the Rust side runs with com_developer 1 */
void QDECL Com_DPrintf( const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	out_append( fmt, ap );
	va_end( ap );
}

/* The Rust side's Com_Printf ends in Sys_Print (shim_rust.c), here */
void ref_shim_append( const char *msg ) {
	int n = strlen( msg );
	if ( n > (int)sizeof( out ) - 1 - outlen ) {
		n = sizeof( out ) - 1 - outlen;
	}
	memcpy( out + outlen, msg, n );
	outlen += n;
	out[outlen] = 0;
}

/* Copies what has been printed since the last call (NUL-terminated,
   truncated to size) and clears it; returns its length. */
int ref_shim_take_output( char *buf, int size ) {
	int n = outlen < size - 1 ? outlen : size - 1;
	memcpy( buf, out, n );
	buf[n] = 0;
	outlen = 0;
	return n;
}

void QDECL Com_Error( int level, const char *fmt, ... ) {
	va_list ap;
	va_start( ap, fmt );
	vfprintf( stderr, fmt, ap );
	va_end( ap );
	abort();
}

/* The zone, as plain malloc */
char *CopyString( const char *in ) {
	char *s = malloc( strlen( in ) + 1 );
	strcpy( s, in );
	return s;
}

void Z_Free( void *ptr ) {
	free( ptr );
}

/* The zone, zero-filled as Z_Malloc's is */
void *Z_Malloc( int size ) {
	return calloc( 1, size );
}

/* Small allocations, as plain malloc */
void *S_Malloc( int size ) {
	return malloc( size );
}

/* The game modules' commands and the server connection: they print, and
   take nothing */
static cvar_t cl_running, sv_running;
cvar_t *com_cl_running = &cl_running;
cvar_t *com_sv_running = &sv_running;

void ref_rust_set_running( int cl, int sv );

void ref_shim_set_running( int cl, int sv ) {
	cl_running.integer = cl;
	sv_running.integer = sv;
	ref_rust_set_running( cl, sv );
}

qboolean CL_GameCommand( void ) {
	Com_Printf( "[cl_game]\n" );
	return qfalse;
}

qboolean SV_GameCommand( void ) {
	Com_Printf( "[sv_game]\n" );
	return qfalse;
}

qboolean UI_GameCommand( void ) {
	Com_Printf( "[ui]\n" );
	return qfalse;
}

void CL_ForwardCommandToServer( const char *string ) {
	Com_Printf( "[forward %s]\n", string );
}

/* common.c's filters, verbatim; both sides share them */
/*
============
Com_StringContains
============
*/
char *Com_StringContains(char *str1, char *str2, int casesensitive) {
	int len, i, j;

	len = strlen(str1) - strlen(str2);
	for (i = 0; i <= len; i++, str1++) {
		for (j = 0; str2[j]; j++) {
			if (casesensitive) {
				if (str1[j] != str2[j]) {
					break;
				}
			}
			else {
				if (toupper(str1[j]) != toupper(str2[j])) {
					break;
				}
			}
		}
		if (!str2[j]) {
			return str1;
		}
	}
	return NULL;
}

/*
============
Com_Filter
============
*/
int Com_Filter(char *filter, char *name, int casesensitive)
{
	char buf[MAX_TOKEN_CHARS];
	char *ptr;
	int i, found;

	while(*filter) {
		if (*filter == '*') {
			filter++;
			for (i = 0; *filter; i++) {
				if (*filter == '*' || *filter == '?') break;
				buf[i] = *filter;
				filter++;
			}
			buf[i] = '\0';
			if (strlen(buf)) {
				ptr = Com_StringContains(name, buf, casesensitive);
				if (!ptr) return qfalse;
				name = ptr + strlen(buf);
			}
		}
		else if (*filter == '?') {
			filter++;
			name++;
		}
		else if (*filter == '[' && *(filter+1) == '[') {
			filter++;
		}
		else if (*filter == '[') {
			filter++;
			found = qfalse;
			while(*filter && !found) {
				if (*filter == ']' && *(filter+1) != ']') break;
				if (*(filter+1) == '-' && *(filter+2) && (*(filter+2) != ']' || *(filter+3) == ']')) {
					if (casesensitive) {
						if (*name >= *filter && *name <= *(filter+2)) found = qtrue;
					}
					else {
						if (toupper(*name) >= toupper(*filter) &&
							toupper(*name) <= toupper(*(filter+2))) found = qtrue;
					}
					filter += 3;
				}
				else {
					if (casesensitive) {
						if (*filter == *name) found = qtrue;
					}
					else {
						if (toupper(*filter) == toupper(*name)) found = qtrue;
					}
					filter++;
				}
			}
			if (!found) return qfalse;
			while(*filter) {
				if (*filter == ']' && *(filter+1) != ']') break;
				filter++;
			}
			filter++;
			name++;
		}
		else {
			if (casesensitive) {
				if (*filter != *name) return qfalse;
			}
			else {
				if (toupper(*filter) != toupper(*name)) return qfalse;
			}
			filter++;
			name++;
		}
	}
	return qtrue;
}

/*
============
Com_FilterPath
============
*/
int Com_FilterPath(char *filter, char *name, int casesensitive)
{
	int i;
	char new_filter[MAX_QPATH];
	char new_name[MAX_QPATH];

	for (i = 0; i < MAX_QPATH-1 && filter[i]; i++) {
		if ( filter[i] == '\\' || filter[i] == ':' ) {
			new_filter[i] = '/';
		}
		else {
			new_filter[i] = filter[i];
		}
	}
	new_filter[i] = '\0';
	for (i = 0; i < MAX_QPATH-1 && name[i]; i++) {
		if ( name[i] == '\\' || name[i] == ':' ) {
			new_name[i] = '/';
		}
		else {
			new_name[i] = name[i];
		}
	}
	new_name[i] = '\0';
	return Com_Filter(new_filter, new_name, casesensitive);
}


/* ---- for files.c: the system, hunk and common.c parts it calls ---- */

/* The real Sys_ListFiles (unix_shared.c), with the result sorted: the two
   worlds list separate copies of a tree, whose readdir orders can differ. */
#include <dirent.h>
#include <sys/stat.h>

#define	SHIM_MAX_FOUND_FILES	0x1000

static int shim_cmp( const void *a, const void *b ) {
	return strcmp( *(char **)a, *(char **)b );
}

static void shim_ListFilteredFiles( const char *basedir, char *subdirs, char *filter, char **list, int *numfiles ) {
	char		search[MAX_OSPATH], newsubdirs[MAX_OSPATH];
	char		filename[MAX_OSPATH];
	DIR			*fdir;
	struct dirent *d;
	struct stat st;

	if ( *numfiles >= SHIM_MAX_FOUND_FILES - 1 ) {
		return;
	}
	if (strlen(subdirs)) {
		Com_sprintf( search, sizeof(search), "%s/%s", basedir, subdirs );
	} else {
		Com_sprintf( search, sizeof(search), "%s", basedir );
	}
	if ((fdir = opendir(search)) == NULL) {
		return;
	}
	while ((d = readdir(fdir)) != NULL) {
		Com_sprintf(filename, sizeof(filename), "%s/%s", search, d->d_name);
		if (stat(filename, &st) == -1)
			continue;
		if (st.st_mode & S_IFDIR) {
			if (Q_stricmp(d->d_name, ".") && Q_stricmp(d->d_name, "..")) {
				if (strlen(subdirs)) {
					Com_sprintf( newsubdirs, sizeof(newsubdirs), "%s/%s", subdirs, d->d_name);
				} else {
					Com_sprintf( newsubdirs, sizeof(newsubdirs), "%s", d->d_name);
				}
				shim_ListFilteredFiles( basedir, newsubdirs, filter, list, numfiles );
			}
		}
		if ( *numfiles >= SHIM_MAX_FOUND_FILES - 1 ) {
			break;
		}
		Com_sprintf( filename, sizeof(filename), "%s/%s", subdirs, d->d_name );
		if (!Com_FilterPath( filter, filename, qfalse ))
			continue;
		list[ *numfiles ] = CopyString( filename );
		(*numfiles)++;
	}
	closedir(fdir);
}

char **Sys_ListFiles( const char *directory, const char *extension, char *filter, int *numfiles, qboolean wantsubs ) {
	struct dirent *d;
	DIR		*fdir;
	qboolean dironly = wantsubs;
	char		search[MAX_OSPATH];
	int			nfiles;
	char		**listCopy;
	char		*list[SHIM_MAX_FOUND_FILES];
	int			i;
	struct stat st;

	if (filter) {
		nfiles = 0;
		shim_ListFilteredFiles( directory, "", filter, list, &nfiles );
		list[ nfiles ] = 0;
		*numfiles = nfiles;
		if (!nfiles)
			return NULL;
		qsort( list, nfiles, sizeof( list[0] ), shim_cmp );
		listCopy = Z_Malloc( ( nfiles + 1 ) * sizeof( *listCopy ) );
		for ( i = 0 ; i < nfiles ; i++ ) {
			listCopy[i] = list[i];
		}
		listCopy[i] = NULL;
		return listCopy;
	}

	if ( !extension)
		extension = "";
	if ( extension[0] == '/' && extension[1] == 0 ) {
		extension = "";
		dironly = qtrue;
	}

	nfiles = 0;
	if ((fdir = opendir(directory)) == NULL) {
		*numfiles = 0;
		return NULL;
	}
	while ((d = readdir(fdir)) != NULL) {
		Com_sprintf(search, sizeof(search), "%s/%s", directory, d->d_name);
		if (stat(search, &st) == -1)
			continue;
		if ((dironly && !(st.st_mode & S_IFDIR)) ||
			(!dironly && (st.st_mode & S_IFDIR)))
			continue;
		if (*extension) {
			if ( strlen( d->d_name ) < strlen( extension ) ||
				Q_stricmp( d->d_name + strlen( d->d_name ) - strlen( extension ), extension ) ) {
				continue;
			}
		}
		if ( nfiles == SHIM_MAX_FOUND_FILES - 1 )
			break;
		list[ nfiles ] = CopyString( d->d_name );
		nfiles++;
	}
	list[ nfiles ] = 0;
	closedir(fdir);

	*numfiles = nfiles;
	if ( !nfiles ) {
		return NULL;
	}
	qsort( list, nfiles, sizeof( list[0] ), shim_cmp );
	listCopy = Z_Malloc( ( nfiles + 1 ) * sizeof( *listCopy ) );
	for ( i = 0 ; i < nfiles ; i++ ) {
		listCopy[i] = list[i];
	}
	listCopy[i] = NULL;
	return listCopy;
}

void Sys_FreeFileList( char **list ) {
	int		i;

	if ( !list ) {
		return;
	}
	for ( i = 0 ; list[i] ; i++ ) {
		Z_Free( list[i] );
	}
	Z_Free( list );
}

void Sys_Mkdir( const char *path ) {
	mkdir( path, 0777 );
}

/* The tests always set the paths */
char *Sys_DefaultCDPath( void ) { return ""; }
char *Sys_DefaultInstallPath( void ) { return ""; }
char *Sys_DefaultHomePath( void ) { return ""; }

/* The temp hunk, as plain malloc */
void *Hunk_AllocateTempMemory( int size ) { return malloc( size ); }
void Hunk_FreeTempMemory( void *buf ) { free( buf ); }
void Hunk_ClearTempMemory( void ) { }

void S_ClearSoundBuffer( void ) { }
void Com_StartupVariable( const char *match ) { }
/* common.c's, as the reference builds it (cref_*): the port's FS_Startup
   calls the real one too */
void cref_Com_ReadCDKey( const char *filename );
void cref_Com_AppendCDKey( const char *filename );
void Com_ReadCDKey( const char *filename ) { cref_Com_ReadCDKey( filename ); }
void Com_AppendCDKey( const char *filename ) { cref_Com_AppendCDKey( filename ); }
qboolean Com_SafeMode( void ) { return qfalse; }

cvar_t *com_journal;
fileHandle_t com_journalDataFile;
qboolean com_fullyInitialized;

void ref_rust_set_fully_initialized( int on );

void ref_shim_set_fully_initialized( int on ) {
	com_fullyInitialized = on;
	ref_rust_set_fully_initialized( on );
}

/* files.c's stream calls, here the reference's own: rename.h makes these
   ref_Sys_* calling ref_FS_*, and shim_rust.c has the port's. As in
   unix_main.c. */
void Sys_BeginStreamedFile( fileHandle_t f, int readAhead ) { }
void Sys_EndStreamedFile( fileHandle_t f ) { }
int Sys_StreamedRead( void *buffer, int size, int count, fileHandle_t f ) {
	return FS_Read( buffer, size * count, f );
}
void Sys_StreamSeek( fileHandle_t f, int offset, int origin ) {
	FS_Seek( f, offset, origin );
}

/* The hunk: one block, allocated from the top down as h_high is, so that
   cm_load.c's pointer differences between allocations stay small. Shared
   by the C and the Rust; tests clear it between maps. */
#define SHIM_HUNK_SIZE ( 512 << 20 )
static unsigned char *hunk;
static int hunk_used;

void *Hunk_Alloc( int size, ha_pref preference ) {
	void *buf;
	if ( !hunk ) {
		hunk = calloc( 1, SHIM_HUNK_SIZE );
	}
	size = ( size + 31 ) & ~31;
	if ( size < 0 || hunk_used + size > SHIM_HUNK_SIZE ) {
		fprintf( stderr, "Hunk_Alloc failed on %i\n", size );
		abort();
	}
	hunk_used += size;
	buf = hunk + SHIM_HUNK_SIZE - hunk_used;
	memset( buf, 0, size );
	return buf;
}

void ref_rust_hunk_clear( void );

void ref_shim_hunk_clear( void ) {
	hunk_used = 0;
	ref_rust_hunk_clear();
}

int ref_shim_hunk_used( void ) {
	return hunk_used;
}

/* The bot library's debug polygons: printed, so both sides can be compared */
void BotDrawDebugPolygons( void ( *drawPoly )( int color, int numPoints, float *points ), int value ) {
	Com_Printf( "[botdraw %d]\n", value );
}

/* vm.c's, for the reference's vm_interpreted.c: no debug output, and
   VM_ValueToSymbol verbatim (the Rust side has vm.rs's) */
void VM_Debug( int level ) {
}

const char *VM_ValueToSymbol( vm_t *vm, int value ) {
	vmSymbol_t	*sym;
	static char		text[MAX_TOKEN_CHARS];

	sym = vm->symbols;
	if ( !sym ) {
		return "NO SYMBOLS";
	}

	// find the symbol
	while ( sym->next && sym->next->symValue <= value ) {
		sym = sym->next;
	}

	if ( value == sym->symValue ) {
		return sym->symName;
	}

	Com_sprintf( text, sizeof( text ), "%s+%i", sym->symName, value - sym->symValue );

	return text;
}
