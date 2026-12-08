/* A game module for the Sys_LoadDll tests: dllEntry calls the system call
   it is given once, vmMain doubles its command. Built by build.rs as
   qagamex86_64.so, and without vmMain as nomainx86_64.so. */
#include <stdint.h>

static intptr_t ( *syscall_fn )( intptr_t arg, ... );

void dllEntry( intptr_t ( *syscallptr )( intptr_t arg, ... ) ) {
	syscall_fn = syscallptr;
	syscall_fn( 42, 7 );
}

#ifndef NO_VMMAIN
intptr_t vmMain( int command, ... ) {
	return command * 2;
}
#endif
