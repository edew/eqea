/* What the reference files need from the rest of the engine. */
#include <string.h>
#include "q_shared.h"
#include "qcommon.h"

void Com_Memset( void *dest, const int val, const size_t count ) {
	memset( dest, val, count );
}

void Com_Memcpy( void *dest, const void *src, const size_t count ) {
	memcpy( dest, src, count );
}

/* huffman.c declares it */
int oldsize;

size_t ref_sizeof_huffman_t( void ) {
	return sizeof( huffman_t );
}

size_t ref_sizeof_node_t( void ) {
	return sizeof( node_t );
}
