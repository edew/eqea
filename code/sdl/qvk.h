/*
===========================================================================
Copyright (C) 1999-2005 Id Software, Inc.

This file is part of Quake III Arena source code.

Quake III Arena source code is free software; you can redistribute it
and/or modify it under the terms of the GNU General Public License as
published by the Free Software Foundation; either version 2 of the License,
or (at your option) any later version.

Quake III Arena source code is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License
along with Foobar; if not, write to the Free Software
Foundation, Inc., 51 Franklin St, Fifth Floor, Boston, MA  02110-1301  USA
===========================================================================
*/
/*
** qvk.h: the Vulkan backend (rust/q3vk), which provides the OpenGL 1.x
** functions the renderer calls, on Vulkan. r_glDriver "vulkan" selects it.
*/
#ifndef QVK_H
#define QVK_H

#include <stdint.h>

#define QVK_DRIVER_NAME "vulkan"

typedef struct {
	// console print; the string ends in a newline
	void ( *print )( const char *msg );
	// create a VkSurfaceKHR for the window on a VkInstance; nonzero on success
	int ( *create_surface )( uint64_t instance, uint64_t *surface );
	// instance extensions the window system needs
	const char * const *instance_extensions;
	unsigned int num_instance_extensions;
	// the size the renderer draws at
	int width, height;
	// Khronos validation: 0 off, 1 on, anything else on in debug builds
	int validation;
	int swap_interval;
} qvk_init_t;

int qvk_init( const qvk_init_t *init );
void qvk_shutdown( void );
void qvk_swap_buffers( void );
void qvk_set_swap_interval( int interval );
void *qvk_get_proc_address( const char *name );
unsigned int qvk_validation_errors( void );

// set by QGL_Init when r_glDriver names the Vulkan backend
extern int qgl_vulkan;

#endif
