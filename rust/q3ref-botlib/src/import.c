/* The botlib_import_t the q3botlib tests give to both botlibs, the C (ref_)
   and the Rust: printing, memory and files, with every call logged to one
   output buffer, so a test runs one side, takes the output, runs the other
   and compares. The world (traces, contents, entity data) is filled in by
   the tests in Rust; the defaults here are an empty world.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#include "q_shared.h"
#include "botlib.h"

/* ---- the output log ---------------------------------------------------- */

#define OUT_SIZE ( 64 << 20 )
static char *out;
static int out_len;

void bt_out_append( const char *s, int n ) {
	if ( !out ) {
		out = malloc( OUT_SIZE );
	}
	if ( out_len + n > OUT_SIZE ) {
		n = OUT_SIZE - out_len;
	}
	memcpy( out + out_len, s, n );
	out_len += n;
}

void bt_out_printf( const char *fmt, ... ) {
	char buf[4096];
	va_list ap;
	int n;

	va_start( ap, fmt );
	n = vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	if ( n > (int)sizeof( buf ) - 1 ) {
		n = sizeof( buf ) - 1;
	}
	bt_out_append( buf, n );
}

/* copies out up to size bytes of the log and clears it; returns the length */
int bt_take_output( char *buf, int size ) {
	int n = out_len < size ? out_len : size;
	if ( n > 0 ) {
		memcpy( buf, out, n );
	}
	out_len = 0;
	return n;
}

int bt_output_length( void ) {
	return out_len;
}

/* BotImport_Print (sv_bot.c), into the log */
static void QDECL bt_Print( int type, char *fmt, ... ) {
	char str[2048];
	va_list ap;

	va_start( ap, fmt );
	vsnprintf( str, sizeof( str ), fmt, ap );
	va_end( ap );

	switch ( type ) {
	case PRT_MESSAGE: bt_out_printf( "%s", str ); break;
	case PRT_WARNING: bt_out_printf( S_COLOR_YELLOW "Warning: %s", str ); break;
	case PRT_ERROR: bt_out_printf( S_COLOR_RED "Error: %s", str ); break;
	case PRT_FATAL: bt_out_printf( S_COLOR_RED "Fatal: %s", str ); break;
	case PRT_EXIT: bt_out_printf( S_COLOR_RED "Exit: %s", str ); break;
	default: bt_out_printf( "unknown print type\n" ); break;
	}
}

/* ---- memory -------------------------------------------------------------- */

/* Each zone block has a 16-byte header with its size, so the block keeps
   malloc's 16-byte alignment, as the engine's zone does for the botlib. */
static int fill_byte = 0xa5;
static int log_allocs;
static int live_blocks, live_bytes;

void bt_set_fill( int byte ) {
	fill_byte = byte;
}

void bt_log_allocs( int on ) {
	log_allocs = on;
}

int bt_live_blocks( void ) {
	return live_blocks;
}

int bt_live_bytes( void ) {
	return live_bytes;
}

static void *bt_GetMemory( int size ) {
	unsigned char *p = malloc( size + 16 );
	*(int *)p = size;
	memset( p + 16, fill_byte, size );
	live_blocks++;
	live_bytes += size;
	if ( log_allocs ) {
		bt_out_printf( "[alloc %d]\n", size );
	}
	return p + 16;
}

static void bt_FreeMemory( void *ptr ) {
	unsigned char *p = (unsigned char *)ptr - 16;
	live_blocks--;
	live_bytes -= *(int *)p;
	if ( log_allocs ) {
		bt_out_printf( "[free %d]\n", *(int *)p );
	}
	memset( p, 0xdd, 16 + *(int *)p );
	free( p );
}

static int bt_AvailableMemory( void ) {
	return 64 << 20;
}

/* the hunk: cleared blocks kept until bt_hunk_clear */
typedef struct hunkblock_s {
	struct hunkblock_s *next;
	long double align;
} hunkblock_t;
static hunkblock_t *hunk;

static void *bt_HunkAlloc( int size ) {
	hunkblock_t *b = calloc( 1, sizeof( hunkblock_t ) + size );
	b->next = hunk;
	hunk = b;
	if ( log_allocs ) {
		bt_out_printf( "[hunk %d]\n", size );
	}
	return b + 1;
}

void bt_hunk_clear( void ) {
	while ( hunk ) {
		hunkblock_t *b = hunk;
		hunk = b->next;
		free( b );
	}
}

/* ---- files: an in-memory file system ------------------------------------- */

typedef struct vfile_s {
	char name[MAX_QPATH];
	unsigned char *data;
	int len, cap;
	struct vfile_s *next;
} vfile_t;
static vfile_t *files;

#define MAX_HANDLES 64
static struct {
	vfile_t *f;
	int pos;
	int used;
} handles[MAX_HANDLES];

/* FS_FilenameCompare: case and slashes don't matter */
static int namecmp( const char *a, const char *b ) {
	int c1, c2;
	do {
		c1 = *a++;
		c2 = *b++;
		if ( c1 >= 'a' && c1 <= 'z' ) c1 -= 'a' - 'A';
		if ( c2 >= 'a' && c2 <= 'z' ) c2 -= 'a' - 'A';
		if ( c1 == '\\' || c1 == ':' ) c1 = '/';
		if ( c2 == '\\' || c2 == ':' ) c2 = '/';
		if ( c1 != c2 ) return -1;
	} while ( c1 );
	return 0;
}

static vfile_t *find( const char *name ) {
	vfile_t *f;
	for ( f = files; f; f = f->next ) {
		if ( !namecmp( f->name, name ) ) return f;
	}
	return NULL;
}

static void put( vfile_t *f, const void *data, int len ) {
	if ( f->len + len > f->cap ) {
		f->cap = ( f->len + len ) * 2 + 16;
		f->data = realloc( f->data, f->cap );
	}
	memcpy( f->data + f->len, data, len );
	f->len += len;
}

static vfile_t *create( const char *name ) {
	vfile_t *f = find( name );
	if ( !f ) {
		f = calloc( 1, sizeof( *f ) );
		Q_strncpyz( f->name, name, sizeof( f->name ) );
		f->next = files;
		files = f;
	}
	f->len = 0;
	return f;
}

void bt_vfs_add( const char *name, const void *data, int len ) {
	put( create( name ), data, len );
}

/* a file's contents, or NULL (with *len -1) */
const void *bt_vfs_get( const char *name, int *len ) {
	vfile_t *f = find( name );
	*len = f ? f->len : -1;
	return f ? f->data : NULL;
}

void bt_vfs_remove( const char *name ) {
	vfile_t **p;
	for ( p = &files; *p; p = &( *p )->next ) {
		if ( !namecmp( ( *p )->name, name ) ) {
			vfile_t *f = *p;
			*p = f->next;
			free( f->data );
			free( f );
			return;
		}
	}
}

static int newhandle( vfile_t *f ) {
	int i;
	for ( i = 1; i < MAX_HANDLES; i++ ) {
		if ( !handles[i].used ) {
			handles[i].used = 1;
			handles[i].f = f;
			handles[i].pos = 0;
			return i;
		}
	}
	bt_out_printf( "[out of file handles]\n" );
	return 0;
}

int bt_open_handles( void ) {
	int i, n = 0;
	for ( i = 1; i < MAX_HANDLES; i++ ) {
		n += handles[i].used;
	}
	return n;
}

static int bt_FS_FOpenFile( const char *qpath, fileHandle_t *file, fsMode_t mode ) {
	vfile_t *f;

	bt_out_printf( "[open %s %d]\n", qpath, mode );
	if ( mode == FS_READ ) {
		f = find( qpath );
		if ( !f ) {
			if ( file ) *file = 0;
			return -1;
		}
		if ( file ) *file = newhandle( f );
		return f->len;
	}
	f = mode == FS_WRITE ? create( qpath ) : find( qpath );
	if ( !f ) f = create( qpath );
	*file = newhandle( f );
	handles[*file].pos = f->len;
	return 0;
}

static int bt_FS_Read( void *buffer, int len, fileHandle_t h ) {
	vfile_t *f;
	int n;

	if ( h <= 0 || h >= MAX_HANDLES || !handles[h].used ) {
		bt_out_printf( "[read on bad handle %d]\n", h );
		return 0;
	}
	f = handles[h].f;
	n = f->len - handles[h].pos;
	if ( n > len ) n = len;
	if ( n < 0 ) n = 0;
	memcpy( buffer, f->data + handles[h].pos, n );
	handles[h].pos += n;
	return n;
}

static int bt_FS_Write( const void *buffer, int len, fileHandle_t h ) {
	if ( h <= 0 || h >= MAX_HANDLES || !handles[h].used ) {
		bt_out_printf( "[write on bad handle %d]\n", h );
		return 0;
	}
	put( handles[h].f, buffer, len );
	handles[h].pos = handles[h].f->len;
	return len;
}

static void bt_FS_FCloseFile( fileHandle_t h ) {
	if ( h <= 0 || h >= MAX_HANDLES || !handles[h].used ) {
		bt_out_printf( "[close on bad handle %d]\n", h );
		return;
	}
	bt_out_printf( "[close %s]\n", handles[h].f->name );
	handles[h].used = 0;
}

static int bt_FS_Seek( fileHandle_t h, long offset, int origin ) {
	int pos;
	if ( h <= 0 || h >= MAX_HANDLES || !handles[h].used ) {
		bt_out_printf( "[seek on bad handle %d]\n", h );
		return -1;
	}
	bt_out_printf( "[seek %ld %d]\n", offset, origin );
	switch ( origin ) {
	case FS_SEEK_CUR: pos = handles[h].pos + offset; break;
	case FS_SEEK_END: pos = handles[h].f->len + offset; break;
	case FS_SEEK_SET: pos = offset; break;
	default: return -1;
	}
	if ( pos < 0 ) pos = 0;
	if ( pos > handles[h].f->len ) pos = handles[h].f->len;
	handles[h].pos = pos;
	return 0;
}

/* ---- the world: empty unless the test fills it in ------------------------- */

static void bt_Trace( bsp_trace_t *trace, vec3_t start, vec3_t mins, vec3_t maxs, vec3_t end, int passent, int contentmask ) {
	memset( trace, 0, sizeof( *trace ) );
	trace->fraction = 1;
	VectorCopy( end, trace->endpos );
	trace->ent = ENTITYNUM_NONE;
}

static int bt_PointContents( vec3_t point ) {
	return 0;
}

static int bt_inPVS( vec3_t p1, vec3_t p2 ) {
	return 1;
}

static char *bt_BSPEntityData( void ) {
	return "";
}

static void bt_BSPModelMinsMaxsOrigin( int modelnum, vec3_t angles, vec3_t mins, vec3_t maxs, vec3_t origin ) {
	VectorClear( mins );
	VectorClear( maxs );
	if ( origin ) VectorClear( origin );
}

static void bt_BotClientCommand( int client, char *command ) {
	bt_out_printf( "[client %d: %s]\n", client, command );
}

static int debuglines;

static int bt_DebugLineCreate( void ) {
	return ++debuglines;
}

static void bt_DebugLineDelete( int line ) {
}

static void bt_DebugLineShow( int line, vec3_t start, vec3_t end, int color ) {
}

static int bt_DebugPolygonCreate( int color, int numPoints, vec3_t *points ) {
	return 0;
}

static void bt_DebugPolygonDelete( int id ) {
}

void bt_default_import( botlib_import_t *imp ) {
	memset( imp, 0, sizeof( *imp ) );
	imp->Print = bt_Print;
	imp->Trace = bt_Trace;
	imp->EntityTrace = bt_Trace;
	imp->PointContents = bt_PointContents;
	imp->inPVS = bt_inPVS;
	imp->BSPEntityData = bt_BSPEntityData;
	imp->BSPModelMinsMaxsOrigin = bt_BSPModelMinsMaxsOrigin;
	imp->BotClientCommand = bt_BotClientCommand;
	imp->GetMemory = bt_GetMemory;
	imp->FreeMemory = bt_FreeMemory;
	imp->AvailableMemory = bt_AvailableMemory;
	imp->HunkAlloc = bt_HunkAlloc;
	imp->FS_FOpenFile = bt_FS_FOpenFile;
	imp->FS_Read = bt_FS_Read;
	imp->FS_Write = bt_FS_Write;
	imp->FS_FCloseFile = bt_FS_FCloseFile;
	imp->FS_Seek = bt_FS_Seek;
	imp->DebugLineCreate = bt_DebugLineCreate;
	imp->DebugLineDelete = bt_DebugLineDelete;
	imp->DebugLineShow = bt_DebugLineShow;
	imp->DebugPolygonCreate = bt_DebugPolygonCreate;
	imp->DebugPolygonDelete = bt_DebugPolygonDelete;
}

/* ---- oracle calls Rust cannot declare ------------------------------------ */

long double ref_ReadSignedFloat( void *script );

void bt_ref_ReadSignedFloat( void *script, unsigned char *out ) {
	long double v = ref_ReadSignedFloat( script );
	memset( out, 0, 16 );
	memcpy( out, &v, 10 );
}
