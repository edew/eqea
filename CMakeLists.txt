# Quake III Arena for x86-64 Linux: the client (SDL3 window, input and
# sound; the Vulkan renderer backend in rust/q3vk), the dedicated server and
# the baseq3/missionpack game modules. The C files already ported to Rust
# (rust/qcommon) are gone from code/; id's original C is in upstream/.
#
#   cmake -S . -B build/x64-vk -G Ninja && ninja -C build/x64-vk
#
# The file lists follow id's quake3.vcproj (in upstream/code), which is the
# authority on what goes into each binary.

cmake_minimum_required(VERSION 3.20)
project(quake3 C)

if(NOT CMAKE_BUILD_TYPE)
	set(CMAKE_BUILD_TYPE Release)
endif()
option(Q3_SANITIZE "Build with AddressSanitizer and UndefinedBehaviorSanitizer" OFF)
option(Q3_WARN_64 "Warn about pointer/int casts" ON)

if(NOT CMAKE_SIZEOF_VOID_P EQUAL 8 OR NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(x86_64|AMD64|amd64)$")
	message(FATAL_ERROR "only x86-64 is supported (id's i386 build is in upstream/)")
endif()
set(Q3_ARCH x86_64)

option(Q3_SDL_BUNDLED "Build SDL3 from source even if the system has it" OFF)
find_program(Q3_CARGO cargo HINTS $ENV{HOME}/.cargo/bin)
if(NOT Q3_CARGO)
	message(FATAL_ERROR "cargo not found: the engine needs the Rust crates in rust/")
endif()
set(Q3_SDL_VERSION 3.4.22)

# SDL3 comes first, so none of this project's flags (C90, -fcommon,
# sanitizers) apply to it. Without a system SDL3 (libsdl3-dev), build the
# source the sdl3 Rust crate's bundled build uses, fetched by cargo.
if(NOT Q3_SDL_BUNDLED)
	find_package(SDL3 CONFIG QUIET)
endif()
if(SDL3_FOUND)
	message(STATUS "SDL3: system ${SDL3_VERSION}")
else()
	set(Q3_SDL_SOURCE "" CACHE PATH "SDL3 source tree (default: fetched by cargo)")
	if(NOT Q3_SDL_SOURCE)
		execute_process(
			COMMAND ${CMAKE_SOURCE_DIR}/cmake/fetch-sdl3.sh
				${CMAKE_BINARY_DIR}/sdl3-fetch ${Q3_SDL_VERSION}
			OUTPUT_VARIABLE fetched RESULT_VARIABLE rc)
		if(NOT rc EQUAL 0 OR NOT EXISTS ${fetched}/CMakeLists.txt)
			message(FATAL_ERROR "could not fetch the SDL3 source; install libsdl3-dev or set Q3_SDL_SOURCE")
		endif()
		set(Q3_SDL_SOURCE ${fetched} CACHE PATH "SDL3 source tree (default: fetched by cargo)" FORCE)
	endif()
	message(STATUS "SDL3: building ${Q3_SDL_SOURCE}")
	set(SDL_SHARED OFF CACHE BOOL "" FORCE)
	set(SDL_STATIC ON CACHE BOOL "" FORCE)
	set(SDL_TEST_LIBRARY OFF CACHE BOOL "" FORCE)
	set(SDL_TESTS OFF CACHE BOOL "" FORCE)
	set(SDL_EXAMPLES OFF CACHE BOOL "" FORCE)
	set(SDL_DISABLE_INSTALL ON CACHE BOOL "" FORCE)
	# optional X11 extensions: use those whose headers are installed
	set(Q3_SDL_X11_HEADERS XCURSOR X11/Xcursor/Xcursor.h XFIXES X11/extensions/Xfixes.h
		XINPUT X11/extensions/XInput2.h XRANDR X11/extensions/Xrandr.h
		XSCRNSAVER X11/extensions/scrnsaver.h XTEST X11/extensions/XTest.h)
	while(Q3_SDL_X11_HEADERS)
		list(POP_FRONT Q3_SDL_X11_HEADERS ext header)
		find_path(have ${header} NO_CACHE)
		if(have)
			set(SDL_X11_${ext} ON CACHE BOOL "" FORCE)
		else()
			set(SDL_X11_${ext} OFF CACHE BOOL "" FORCE)
			message(STATUS "SDL3: no ${header}, building without X11 ${ext}")
		endif()
	endwhile()
	add_subdirectory(${Q3_SDL_SOURCE} sdl3 EXCLUDE_FROM_ALL SYSTEM)
endif()

set(C ${CMAKE_SOURCE_DIR}/code)

# The code is gnu89, shares tentative definitions between files and
# type-puns floats; chars are signed on every platform id shipped.
set(CMAKE_C_STANDARD 90)
set(CMAKE_C_EXTENSIONS ON)
# Hashes and random number generators rely on signed overflow wrapping.
add_compile_options(-pipe -fsigned-char -fcommon -fno-strict-aliasing -fwrapv)
set(CMAKE_C_FLAGS_RELEASE "-O2 -DNDEBUG")
set(CMAKE_C_FLAGS_RELWITHDEBINFO "-O2 -g -DNDEBUG")
if(Q3_WARN_64)
	add_compile_options($<$<COMPILE_LANGUAGE:C>:-Wpointer-to-int-cast>
		$<$<COMPILE_LANGUAGE:C>:-Wint-to-pointer-cast>)
endif()
if(Q3_SANITIZE)
	add_compile_options(-fsanitize=address,undefined -fno-omit-frame-pointer -g)
	add_link_options(-fsanitize=address,undefined)
endif()

set(CMAKE_RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})

# --- engine sources shared by client and dedicated server -----------------

# All of qcommon (common, net_chan, vm, md4, huffman, msg, cvar, cmd,
# unzip, files, cm_*, vm_interpreted) is in rust/qcommon, and q_shared.c and
# q_math.c are in rust/q3shared, linked in through q3client and q3server.

# q3_rust_lib(CRATE): an imported static library that cargo builds from
# rust/CRATE. One per executable, so Rust's runtime is in each just once.
# A Debug build of the game gets a debug build of the Rust, which turns
# Khronos validation on by default.
if(CMAKE_BUILD_TYPE STREQUAL Debug)
	set(Q3_CARGO_PROFILE debug)
	set(Q3_CARGO_FLAG)
else()
	set(Q3_CARGO_PROFILE release)
	set(Q3_CARGO_FLAG --release)
endif()
set(Q3_CARGO_TARGET_DIR ${CMAKE_BINARY_DIR}/cargo)
set(Q3_CARGO_OUT ${Q3_CARGO_TARGET_DIR}/${Q3_CARGO_PROFILE})
set(Q3_CARGO_ENV CARGO_TARGET_DIR=${Q3_CARGO_TARGET_DIR})
if(Q3_SANITIZE)
	# The Rust too: AddressSanitizer through stable rustc's unstable flag
	# (RUSTC_BOOTSTRAP), plus debug assertions and overflow checks. An
	# explicit --target keeps build scripts and proc-macros uninstrumented;
	# std is not rebuilt (its allocations still go through ASan's malloc).
	set(Q3_RUST_TRIPLE x86_64-unknown-linux-gnu)
	list(APPEND Q3_CARGO_ENV RUSTC_BOOTSTRAP=1
		"RUSTFLAGS=-Zsanitizer=address -Cdebug-assertions -Coverflow-checks -Cforce-frame-pointers=yes")
	set(Q3_CARGO_FLAG ${Q3_CARGO_FLAG} --target ${Q3_RUST_TRIPLE})
	set(Q3_CARGO_OUT ${Q3_CARGO_TARGET_DIR}/${Q3_RUST_TRIPLE}/${Q3_CARGO_PROFILE})
endif()
file(GLOB_RECURSE Q3_RUST_DEPENDS CONFIGURE_DEPENDS
	${CMAKE_SOURCE_DIR}/rust/*.rs ${CMAKE_SOURCE_DIR}/rust/*/Cargo.toml
	${CMAKE_SOURCE_DIR}/rust/*/shaders/*)
list(FILTER Q3_RUST_DEPENDS EXCLUDE REGEX "/rust/target/")
list(APPEND Q3_RUST_DEPENDS ${CMAKE_SOURCE_DIR}/rust/Cargo.toml ${CMAKE_SOURCE_DIR}/rust/Cargo.lock)
function(q3_rust_lib crate)
	set(lib ${Q3_CARGO_OUT}/lib${crate}.a)
	add_custom_command(OUTPUT ${lib}
		COMMAND ${CMAKE_COMMAND} -E env ${Q3_CARGO_ENV}
			${Q3_CARGO} build --manifest-path ${CMAKE_SOURCE_DIR}/rust/Cargo.toml
			-p ${crate} ${Q3_CARGO_FLAG}
		DEPENDS ${Q3_RUST_DEPENDS}
		COMMENT "Building ${crate} (cargo, ${Q3_CARGO_PROFILE})"
		USES_TERMINAL VERBATIM)
	add_custom_target(${crate}_cargo DEPENDS ${lib})
	add_library(${crate} STATIC IMPORTED)
	set_target_properties(${crate} PROPERTIES IMPORTED_LOCATION ${lib})
	add_dependencies(${crate} ${crate}_cargo)
endfunction()
# what rustc says a staticlib needs (--print native-static-libs)
set(Q3_RUST_SYSLIBS dl gcc_s util rt pthread m)
# the server (code/server) is rust/q3sv, linked in through q3client and q3server
# botlib (code/botlib) is rust/q3botlib, linked in through q3client and q3server
# The platform layer (unix_*, linux_*, sdl/*, null/*) is rust/q3platform,
# rust/q3sdl and rust/q3null, linked in through q3client and q3server.

# --- client ---------------------------------------------------------------

# the client and sound (code/client) are rust/q3cl, linked in through q3client
# the renderer front end (code/renderer) is rust/q3renderer and jpeg-6 is
# rust/q3jpeg, both linked in through q3client

function(q3_sources out)
	set(l)
	foreach(f ${ARGN})
		list(APPEND l ${C}/${f})
	endforeach()
	set(${out} ${l} PARENT_SCOPE)
endfunction()

# quake3 is all Rust now (q3client); CMake needs one source for the link
file(WRITE ${CMAKE_BINARY_DIR}/quake3_empty.c "")
add_executable(quake3 ${CMAKE_BINARY_DIR}/quake3_empty.c)
q3_rust_lib(q3client)
target_link_libraries(quake3 PRIVATE q3client ${Q3_RUST_SYSLIBS})
# There is no OpenGL: the renderer's GL 1.x calls go to q3vk, which
# implements them on Vulkan.
target_compile_definitions(quake3 PRIVATE USE_SDL)
target_link_libraries(quake3 PRIVATE SDL3::SDL3 ${CMAKE_DL_LIBS} m)

# --- dedicated server -----------------------------------------------------

# q3ded is all Rust now (q3server); CMake needs one source for the link
file(WRITE ${CMAKE_BINARY_DIR}/q3ded_empty.c "")
add_executable(q3ded ${CMAKE_BINARY_DIR}/q3ded_empty.c)
target_compile_definitions(q3ded PRIVATE DEDICATED C_ONLY)
target_link_libraries(q3ded PRIVATE ${CMAKE_DL_LIBS} m)
q3_rust_lib(q3server)
target_link_libraries(q3ded PRIVATE q3server ${Q3_RUST_SYSLIBS})

# --- game modules (native alternatives to the shipped .qvm files) ---------

# q_shared.c and q_math.c: rust/q3shared, linked in as q3modshared
set(BG game/bg_misc.c game/bg_pmove.c game/bg_slidemove.c)
q3_rust_lib(q3modshared)
set(CGAME
	cg_consolecmds cg_draw cg_drawtools cg_effects cg_ents cg_event cg_info
	cg_localents cg_main cg_marks cg_players cg_playerstate cg_predict
	cg_scoreboard cg_servercmds cg_snapshot cg_syscalls cg_view cg_weapons)
list(TRANSFORM CGAME PREPEND cgame/)
list(TRANSFORM CGAME APPEND .c)
set(GAME
	ai_chat ai_cmd ai_dmnet ai_dmq3 ai_main ai_team ai_vcmd g_active g_arenas
	g_bot g_client g_cmds g_combat g_items g_main g_mem g_misc g_missile
	g_mover g_session g_spawn g_svcmds g_syscalls g_target g_team g_trigger
	g_utils g_weapon)
list(TRANSFORM GAME PREPEND game/)
list(TRANSFORM GAME APPEND .c)
set(MPUI ui/ui_atoms.c ui/ui_gameinfo.c ui/ui_main.c ui/ui_players.c ui/ui_shared.c ui/ui_util.c)

function(q3_module name dir)
	q3_sources(src ${ARGN})
	add_library(${name}_${dir} MODULE ${src})
	set_target_properties(${name}_${dir} PROPERTIES PREFIX "" OUTPUT_NAME ${name}${Q3_ARCH}
		LIBRARY_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/${dir}
		POSITION_INDEPENDENT_CODE ON)
	target_link_libraries(${name}_${dir} PRIVATE q3modshared ${Q3_RUST_SYSLIBS} m)
	if(dir STREQUAL missionpack)
		target_compile_definitions(${name}_${dir} PRIVATE MISSIONPACK)
	endif()
endfunction()

# q3_rust_module(CRATE NAME DIR): a game module that is all Rust: cargo
# builds CRATE's cdylib, installed as DIR/NAMEx86_64.so like q3_module's.
function(q3_rust_module crate name dir)
	set(lib ${Q3_CARGO_OUT}/lib${crate}.so)
	set(out ${CMAKE_BINARY_DIR}/${dir}/${name}${Q3_ARCH}.so)
	add_custom_command(OUTPUT ${out}
		COMMAND ${CMAKE_COMMAND} -E env ${Q3_CARGO_ENV}
			${Q3_CARGO} build --manifest-path ${CMAKE_SOURCE_DIR}/rust/Cargo.toml
			-p ${crate} --lib ${Q3_CARGO_FLAG}
		COMMAND ${CMAKE_COMMAND} -E copy ${lib} ${out}
		DEPENDS ${Q3_RUST_DEPENDS}
		COMMENT "Building ${crate} (cargo, ${Q3_CARGO_PROFILE}) as ${dir}/${name}${Q3_ARCH}.so"
		USES_TERMINAL VERBATIM)
	add_custom_target(${name}_${dir} ALL DEPENDS ${out})
endfunction()

q3_module(qagame baseq3 ${GAME} ${BG})
q3_module(cgame baseq3 ${CGAME} ${BG})
q3_rust_module(q3ui ui baseq3)
q3_module(qagame missionpack ${GAME} ${BG})
q3_module(cgame missionpack ${CGAME} cgame/cg_newdraw.c ui/ui_shared.c ${BG})
q3_module(ui missionpack ${MPUI} ui/ui_syscalls.c game/bg_misc.c)
