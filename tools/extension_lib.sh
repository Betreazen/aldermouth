# Имя библиотеки расширения на этой ОС — там, где её ищет game/stealth.gdextension.
# Подключается через `.` из tools/build_extension.sh и tools/ensure_extension.sh: задаёт EXT_LIB.
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) EXT_LIB="stealth_godot.dll" ;;
  Darwin) EXT_LIB="libstealth_godot.dylib" ;;
  *) EXT_LIB="libstealth_godot.so" ;;
esac
