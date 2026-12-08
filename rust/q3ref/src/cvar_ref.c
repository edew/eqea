/* cvar.c with a way for tests to start again from an empty table. */
#include "../../code/qcommon/cvar.c"

void ref_cvar_reset( void ) {
	cvar_vars = NULL;
	cvar_cheats = NULL;
	cvar_modifiedFlags = 0;
	cvar_numIndexes = 0;
	memset( cvar_indexes, 0, sizeof( cvar_indexes ) );
	memset( hashTable, 0, sizeof( hashTable ) );
}

cvar_t *ref_cvar_indexes_base( void ) {
	return cvar_indexes;
}

cvar_t *ref_cvar_list( void ) {
	return cvar_vars;
}

int ref_cvar_modified_flags( void ) {
	return cvar_modifiedFlags;
}
