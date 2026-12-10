# CMake toolchain fragment for Windows/MSVC builds of C/C++ dependencies
# (whisper.cpp via whisper-rs-sys). Forces the static runtime (/MT) to match
# sherpa-onnx's prebuilt static libraries; see .cargo/config.toml.
set(CMAKE_POLICY_DEFAULT_CMP0091 NEW)
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded")
