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

# md4, huffman, msg, cvar, cmd, unzip, files, cm_* and vm_interpreted are
# in rust/qcommon, linked in through q3client and q3server.
set(QCOMMON
	qcommon/common.c qcommon/net_chan.c qcommon/vm.c qcommon/q_struct_sizes.c
	game/q_math.c game/q_shared.c)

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
file(GLOB_RECURSE Q3_RUST_DEPENDS CONFIGURE_DEPENDS
	${CMAKE_SOURCE_DIR}/rust/*.rs ${CMAKE_SOURCE_DIR}/rust/*/Cargo.toml
	${CMAKE_SOURCE_DIR}/rust/*/shaders/*)
list(FILTER Q3_RUST_DEPENDS EXCLUDE REGEX "/rust/target/")
list(APPEND Q3_RUST_DEPENDS ${CMAKE_SOURCE_DIR}/rust/Cargo.toml ${CMAKE_SOURCE_DIR}/rust/Cargo.lock)
function(q3_rust_lib crate)
	set(lib ${Q3_CARGO_TARGET_DIR}/${Q3_CARGO_PROFILE}/lib${crate}.a)
	add_custom_command(OUTPUT ${lib}
		COMMAND ${CMAKE_COMMAND} -E env CARGO_TARGET_DIR=${Q3_CARGO_TARGET_DIR}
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
set(SERVER
	server/sv_bot.c server/sv_ccmds.c server/sv_client.c server/sv_game.c
	server/sv_init.c server/sv_main.c server/sv_net_chan.c server/sv_snapshot.c
	server/sv_world.c)
set(BOTLIB
	be_aas_bspq3 be_aas_cluster be_aas_debug be_aas_entity be_aas_file
	be_aas_main be_aas_move be_aas_optimize be_aas_reach be_aas_route
	be_aas_routealt be_aas_sample be_ai_char be_ai_chat be_ai_gen be_ai_goal
	be_ai_move be_ai_weap be_ai_weight be_ea be_interface l_crc l_libvar l_log
	l_memory l_precomp l_script l_struct)
list(TRANSFORM BOTLIB PREPEND botlib/)
list(TRANSFORM BOTLIB APPEND .c)
set(UNIX
	unix/unix_main.c unix/unix_net.c unix/unix_shared.c unix/linux_common.c
	unix/linux_signals.c)

# --- client ---------------------------------------------------------------

set(CLIENT
	client/cl_cgame.c client/cl_cin.c client/cl_console.c client/cl_input.c
	client/cl_keys.c client/cl_main.c client/cl_net_chan.c client/cl_parse.c
	client/cl_scrn.c client/cl_ui.c client/snd_adpcm.c client/snd_dma.c
	client/snd_mem.c client/snd_mix.c client/snd_wavelet.c)
set(RENDERER
	tr_animation tr_backend tr_bsp tr_cmds tr_curve tr_flares tr_font tr_image
	tr_init tr_light tr_main tr_marks tr_mesh tr_model tr_noise tr_scene
	tr_shade tr_shade_calc tr_shader tr_shadows tr_sky tr_surface tr_world)
list(TRANSFORM RENDERER PREPEND renderer/)
list(TRANSFORM RENDERER APPEND .c)
set(JPEG
	jcapimin jccoefct jccolor jcdctmgr jchuff jcinit jcmainct jcmarker
	jcmaster jcomapi jcparam jcphuff jcprepct jcsample jctrans jdapimin
	jdapistd jdatadst jdatasrc jdcoefct jdcolor jddctmgr jdhuff jdinput
	jdmainct jdmarker jdmaster jdpostct jdsample jdtrans jerror jfdctflt
	jidctflt jmemmgr jmemnobs jutils)
list(TRANSFORM JPEG PREPEND jpeg-6/)
list(TRANSFORM JPEG APPEND .c)
set(UNIX_CLIENT unix/linux_qgl.c sdl/sdl_glimp.c sdl/sdl_input.c sdl/sdl_snd.c)

function(q3_sources out)
	set(l)
	foreach(f ${ARGN})
		list(APPEND l ${C}/${f})
	endforeach()
	set(${out} ${l} PARENT_SCOPE)
endfunction()

q3_sources(CLIENT_SRC ${QCOMMON} ${SERVER} ${BOTLIB} ${UNIX} ${CLIENT}
	${RENDERER} ${JPEG} ${UNIX_CLIENT})
add_executable(quake3 ${CLIENT_SRC})
q3_rust_lib(q3client)
target_link_libraries(quake3 PRIVATE q3client ${Q3_RUST_SYSLIBS})
q3_sources(BOTLIB_ABS ${BOTLIB})
set_source_files_properties(${BOTLIB_ABS} PROPERTIES COMPILE_DEFINITIONS BOTLIB)
# There is no OpenGL: the renderer's GL 1.x calls go to q3vk, which
# implements them on Vulkan. Only the GL headers are needed, for the types.
target_compile_definitions(quake3 PRIVATE USE_SDL)
target_link_libraries(quake3 PRIVATE SDL3::SDL3 ${CMAKE_DL_LIBS} m)

# --- dedicated server -----------------------------------------------------

q3_sources(DED_SRC ${QCOMMON} ${SERVER} ${BOTLIB} ${UNIX}
	null/null_client.c null/null_input.c null/null_snddma.c)
add_executable(q3ded ${DED_SRC})
target_compile_definitions(q3ded PRIVATE DEDICATED C_ONLY)
target_link_libraries(q3ded PRIVATE ${CMAKE_DL_LIBS} m)
q3_rust_lib(q3server)
target_link_libraries(q3ded PRIVATE q3server ${Q3_RUST_SYSLIBS})

# --- game modules (native alternatives to the shipped .qvm files) ---------

set(BG game/bg_misc.c game/bg_pmove.c game/bg_slidemove.c game/q_math.c game/q_shared.c)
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
set(Q3UI
	ui_addbots ui_atoms ui_cdkey ui_cinematics ui_confirm ui_connect
	ui_controls2 ui_credits ui_demo2 ui_display ui_gameinfo ui_ingame
	ui_loadconfig ui_main ui_menu ui_mfield ui_mods ui_network ui_options
	ui_playermodel ui_players ui_playersettings ui_preferences ui_qmenu
	ui_removebots ui_saveconfig ui_serverinfo ui_servers2 ui_setup ui_sound
	ui_sparena ui_specifyserver ui_splevel ui_sppostgame ui_spreset ui_spskill
	ui_startserver ui_team ui_teamorders ui_video)
list(TRANSFORM Q3UI PREPEND q3_ui/)
list(TRANSFORM Q3UI APPEND .c)
set(MPUI ui/ui_atoms.c ui/ui_gameinfo.c ui/ui_main.c ui/ui_players.c ui/ui_shared.c ui/ui_util.c)

function(q3_module name dir)
	q3_sources(src ${ARGN})
	add_library(${name}_${dir} MODULE ${src})
	set_target_properties(${name}_${dir} PROPERTIES PREFIX "" OUTPUT_NAME ${name}${Q3_ARCH}
		LIBRARY_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/${dir}
		POSITION_INDEPENDENT_CODE ON)
	target_link_libraries(${name}_${dir} PRIVATE m)
	if(dir STREQUAL missionpack)
		target_compile_definitions(${name}_${dir} PRIVATE MISSIONPACK)
	endif()
endfunction()

q3_module(qagame baseq3 ${GAME} ${BG})
q3_module(cgame baseq3 ${CGAME} ${BG})
q3_module(ui baseq3 ${Q3UI} ui/ui_syscalls.c game/bg_misc.c game/q_math.c game/q_shared.c)
q3_module(qagame missionpack ${GAME} ${BG})
q3_module(cgame missionpack ${CGAME} cgame/cg_newdraw.c ui/ui_shared.c ${BG})
q3_module(ui missionpack ${MPUI} ui/ui_syscalls.c game/bg_misc.c game/q_math.c game/q_shared.c)
