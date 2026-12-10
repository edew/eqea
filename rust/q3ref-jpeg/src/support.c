/* The test side of the jpeg library's one dependency, the renderer's
   refimport_t: `ri` for the port and `ref_ri` for the oracle (rename.h),
   with the same functions behind both. Everything is per thread, so tests
   can run in parallel: the log, the allocations, the longjmp target.

   ri.Printf and ri.Error write to the log; ri.Error then longjmps to the
   driver (jt_jmp), as Com_Error unwinds to the engine's frame. ri.Malloc
   fills each block with a byte (jt_set_fill), logs its size and refuses
   blocks bigger than JT_MAX_ALLOC with an ri.Error, as Z_Malloc does when it
   cannot allocate; ri.Free logs the block's number, so the order of
   allocations and frees can be compared.

   Part of the GPL Quake III Arena source port, GPLv2 or later. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "q_shared.h"
#include "tr_public.h"
#include "jt.h"

#define JT_MAX_ALLOC ( 64 << 20 )
#define JT_MAX_LIVE ( 256 << 20 )

refimport_t ri;
refimport_t ref_ri;

__thread jmp_buf *jt_jmp;

static __thread char *log_buf;
static __thread int log_len, log_cap;
static __thread int fill = 0xa5;
static __thread int log_allocs = 1;
static __thread int serial;
static __thread long live_bytes;

typedef struct block_s {
	struct block_s *prev, *next;
	int serial;
	int size;
	long pad;	/* 32 bytes: the block after it stays 16-aligned */
} block_t;

static __thread block_t *blocks;

static void out_append( const char *s, int n ) {
	if ( log_len + n + 1 > log_cap ) {
		log_cap = ( log_len + n + 1 ) * 2;
		log_buf = realloc( log_buf, log_cap );
	}
	memcpy( log_buf + log_len, s, n );
	log_len += n;
	log_buf[log_len] = 0;
}

void jt_log( const char *fmt, ... ) {
	char buf[4096];
	va_list ap;
	int n;

	va_start( ap, fmt );
	n = vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	if ( n > (int)sizeof( buf ) - 1 ) {
		n = sizeof( buf ) - 1;
	}
	out_append( buf, n );
}

/* the log since the last call, NUL-terminated; the caller frees it */
char *jt_take_output( int *len ) {
	char *s = log_buf ? log_buf : calloc( 1, 1 );

	*len = log_len;
	log_buf = NULL;
	log_len = log_cap = 0;
	return s;
}

static void QDECL jt_Printf( int level, const char *fmt, ... ) {
	char buf[4096];
	va_list ap;

	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	jt_log( "[print %d] %s", level, buf );
}

static void QDECL jt_Error( int level, const char *fmt, ... ) {
	char buf[4096];
	va_list ap;

	va_start( ap, fmt );
	vsnprintf( buf, sizeof( buf ), fmt, ap );
	va_end( ap );
	jt_log( "[error %d] %s", level, buf );
	if ( !jt_jmp ) {
		fprintf( stderr, "ri.Error outside a driver: %s", buf );
		abort();
	}
	longjmp( *jt_jmp, 1 );
}

static void *jt_Malloc( int bytes ) {
	block_t *b;

	if ( bytes < 0 || bytes > JT_MAX_ALLOC || live_bytes + bytes > JT_MAX_LIVE ) {
		jt_Error( ERR_FATAL, "Malloc: refused %d bytes\n", bytes );
	}
	b = malloc( sizeof( *b ) + bytes );
	if ( !b ) {
		abort();
	}
	memset( b + 1, fill, bytes );
	b->serial = ++serial;
	b->size = bytes;
	b->prev = NULL;
	b->next = blocks;
	if ( blocks ) {
		blocks->prev = b;
	}
	blocks = b;
	live_bytes += bytes;
	if ( log_allocs ) {
		jt_log( "[malloc #%d %d]\n", b->serial, bytes );
	}
	return b + 1;
}

static void jt_Free( void *p ) {
	block_t *b;

	if ( !p ) {
		jt_log( "[free NULL]\n" );
		return;
	}
	b = (block_t *)p - 1;
	if ( log_allocs ) {
		jt_log( "[free #%d %d]\n", b->serial, b->size );
	}
	if ( b->prev ) {
		b->prev->next = b->next;
	} else {
		blocks = b->next;
	}
	if ( b->next ) {
		b->next->prev = b->prev;
	}
	live_bytes -= b->size;
	free( b );
}

/* LoadJPG's ri.Malloc of the output (the drivers' own, not the library's) */
void *jt_ri_malloc( int bytes ) {
	return jt_Malloc( bytes );
}

/* Starts a case: clears the log, frees what the last case leaked (after an
   ri.Error, LoadJPG's output and anything the library had not freed),
   numbers allocations from 1 again. Returns how many blocks were live. */
int jt_reset( int fill_byte, int log_alloc ) {
	int n = 0;
	int len;

	while ( blocks ) {
		block_t *b = blocks;
		blocks = b->next;
		free( b );
		n++;
	}
	live_bytes = 0;
	serial = 0;
	fill = fill_byte;
	log_allocs = log_alloc;
	free( jt_take_output( &len ) );
	return n;
}

int jt_live_blocks( void ) {
	int n = 0;
	block_t *b;

	for ( b = blocks; b; b = b->next ) {
		n++;
	}
	return n;
}

static void jt_PrintMsg( int level, const char *msg ) {
	jt_Printf( level, "%s", msg );
}

static void jt_ErrorMsg( int level, const char *msg ) {
	jt_Error( level, "%s", msg );
}

/* the refimport_t both libraries see */
void jt_init( void ) {
	memset( &ri, 0, sizeof( ri ) );
	ri.Printf = jt_Printf;
	ri.Error = jt_Error;
	ri.Malloc = jt_Malloc;
	ri.Free = jt_Free;
	ref_ri = ri;
	/* the port's ri.Printf and ri.Error take the message formatted
	   (q3types' refimport_t: the port formats at the call site) */
	ri.Printf = (void (QDECL *)( int, const char *, ... ))jt_PrintMsg;
	ri.Error = (void (QDECL *)( int, const char *, ... ))jt_ErrorMsg;
}
