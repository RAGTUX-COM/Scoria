cmake_minimum_required(VERSION 3.22.1)
project(scoria_android_jni C)

set(SCORIA_INCLUDE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../../../../crates/scoria-mobile/include")
set(SCORIA_MOBILE_SO "${CMAKE_CURRENT_SOURCE_DIR}/../jniLibs/${ANDROID_ABI}/libscoria_mobile.so")

if(NOT EXISTS "${SCORIA_MOBILE_SO}")
    message(FATAL_ERROR
        "Missing ${SCORIA_MOBILE_SO}. Run ./mobile/android/scripts/build-rust-jni.sh before building the Android app.")
endif()

add_library(scoria_mobile SHARED IMPORTED)
set_target_properties(scoria_mobile PROPERTIES IMPORTED_LOCATION "${SCORIA_MOBILE_SO}")

add_library(scoria_android_jni SHARED scoria_jni.c)
target_include_directories(scoria_android_jni PRIVATE "${SCORIA_INCLUDE_DIR}")
target_link_libraries(scoria_android_jni scoria_mobile log)
