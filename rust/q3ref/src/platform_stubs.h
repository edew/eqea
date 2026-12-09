/* The platform calls net_chan.c and vm.c make, the same on both sides of a
   test: included by cref_stubs.c (names cref_*) and shim_rust.c (the
   port's names). Sent packets are printed to the test output. */
#include <arpa/inet.h>

void ref_shim_append( const char *msg );

void Sys_SendPacket( int length, const void *data, netadr_t to ) {
	char line[64];
	int i;
	snprintf( line, sizeof( line ), "[packet %d to %d %d.%d.%d.%d:%d]", length, to.type,
		to.ip[0], to.ip[1], to.ip[2], to.ip[3], to.port );
	ref_shim_append( line );
	for ( i = 0; i < length; i++ ) {
		snprintf( line, sizeof( line ), " %02x", ( (const unsigned char *)data )[i] );
		ref_shim_append( line );
	}
	ref_shim_append( "\n" );
}

/* inet_aton only: no name lookups in tests */
qboolean Sys_StringToAdr( const char *s, netadr_t *a ) {
	struct in_addr in;
	memset( a, 0, sizeof( *a ) );
	if ( !inet_aton( s, &in ) ) {
		return qfalse;
	}
	a->type = NA_IP;
	memcpy( a->ip, &in.s_addr, 4 );
	return qtrue;
}

#ifndef PLATFORM_STUBS_NO_DLL
/* no native modules in tests: VM_Create falls back to the .qvm */
void *Sys_LoadDll( const char *name, char *fqpath, intptr_t ( **entryPoint )( int, ... ),
	intptr_t ( *systemcalls )( intptr_t, ... ) ) {
	return NULL;
}

void Sys_UnloadDll( void *dllHandle ) {
}
#endif
