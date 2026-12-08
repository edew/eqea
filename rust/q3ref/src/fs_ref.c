/* files.c with a way for tests to start again from nothing. */
#include "../../code/qcommon/files.c"

void ref_fs_reset( void ) {
	int i;

	if ( fs_searchpaths ) {
		FS_Shutdown( qfalse );
	}
	for ( i = 0 ; i < MAX_FILE_HANDLES ; i++ ) {
		if ( fsh[i].handleFiles.file.o && !fsh[i].zipFile ) {
			fclose( fsh[i].handleFiles.file.o );
		}
	}
	memset( fsh, 0, sizeof( fsh ) );
	for ( i = 0 ; i < MAX_SEARCH_PATHS ; i++ ) {
		if ( fs_serverPakNames[i] ) {
			Z_Free( fs_serverPakNames[i] );
		}
		if ( fs_serverReferencedPakNames[i] ) {
			Z_Free( fs_serverReferencedPakNames[i] );
		}
	}
	memset( fs_serverPakNames, 0, sizeof( fs_serverPakNames ) );
	memset( fs_serverReferencedPakNames, 0, sizeof( fs_serverReferencedPakNames ) );
	memset( fs_serverPaks, 0, sizeof( fs_serverPaks ) );
	memset( fs_serverReferencedPaks, 0, sizeof( fs_serverReferencedPaks ) );
	fs_numServerPaks = 0;
	fs_numServerReferencedPaks = 0;
	fs_reordered = qfalse;
	fs_gamedir[0] = 0;
	fs_debug = fs_homepath = fs_basepath = fs_basegame = fs_cdpath = NULL;
	fs_copyfiles = fs_gamedirvar = fs_restrict = NULL;
	fs_readCount = fs_loadCount = fs_loadStack = fs_packFiles = 0;
	fs_fakeChkSum = 0;
	fs_checksumFeed = 0;
	lastValidBase[0] = 0;
	lastValidGame[0] = 0;
}

int ref_fs_counts( int which ) {
	switch ( which ) {
	case 0: return fs_readCount;
	case 1: return fs_loadCount;
	case 2: return fs_loadStack;
	case 3: return fs_packFiles;
	default: return fs_fakeChkSum;
	}
}

/* A handle's state, for comparing with the port's */
const char *ref_fs_handle( int h, int *out ) {
	fileHandleData_t *f = &fsh[h];
	out[0] = f->zipFile;
	out[1] = f->handleFiles.unique;
	out[2] = f->handleSync;
	out[3] = f->baseOffset;
	out[4] = f->fileSize;
	out[5] = f->streamed;
	out[6] = f->handleFiles.file.o != NULL;
	out[7] = f->zipFilePos;
	return f->name;
}
