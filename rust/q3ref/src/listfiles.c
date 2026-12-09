/* The real Sys_ListFiles (unix_shared.c), sorted, included twice: by
   shim.c, under rename.h, as ref_Sys_ListFiles in the reference's zone, and
   by shim_rust.c as the port's, in the port's zone. One copy for both freed
   the port's lists from the wrong zone ("Z_Free: freed a pointer without
   ZONEID" in compare_files). */
/* Sorted: the two worlds list separate copies of a tree, whose readdir
   orders can differ. */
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

