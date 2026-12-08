/* The stream calls for the port's files.rs, compiled without rename.h so
   FS_Read and FS_Seek are the port's. As in unix_main.c. */
#include "q_shared.h"
#include "qcommon.h"

void Sys_BeginStreamedFile( fileHandle_t f, int readAhead ) { }
void Sys_EndStreamedFile( fileHandle_t f ) { }
int Sys_StreamedRead( void *buffer, int size, int count, fileHandle_t f ) {
	return FS_Read( buffer, size * count, f );
}
void Sys_StreamSeek( fileHandle_t f, int offset, int origin ) {
	FS_Seek( f, offset, origin );
}
