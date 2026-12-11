#!/bin/sh
# Measures the speed numbers of docs/performance.md on the Mac from a release build, and prints
# the median of three runs of each. docs/performance.md, Speed, says what each number means
# and how this script measures it.
#
# The bench's Ruta never meets the Ruta that you run. Each launch gets a HOME of its own in a
# temporary folder, with XDG_CONFIG_HOME and XDG_STATE_HOME in it, so its config file, saved
# windows, terminal files and the socket of its shell host are all there. The script ends the
# bench's Ruta, its shell host and their shells by the process ids that it started, and
# deletes the folder at the end. The folder is under /tmp, because macOS allows a socket path
# of 104 bytes, and the socket lies four folders deep in HOME. The drag test of the frame time
# runs with TMPDIR in the folder too, so its own folder goes with it.
#
# One file outside the folder may change: ~/Library/Preferences/ruta.plist. The bench runs
# the bare binary, which has no bundle id, so GPUI's will_finish_launching writes the key
# NSAutoFillHeuristicControllerEnabled to the preferences domain "ruta" through cfprefsd,
# which ignores HOME and CFFIXED_USER_HOME. The Ruta that you run has its own domain,
# io.github.janlonden.ruta, which the bench never touches.
#
# Each launch opens a window and takes the focus. Don't type while the bench runs, and run it
# while no build, test or other bench uses the cores, with the screen unlocked. It takes about
# 10 minutes.
#
# Usage: ./bench.sh
set -u

cd "$(dirname "$0")"
runs=3
# The settling time after the first frame, before memory and CPU are read.
settle=10
idle_seconds=60
# How long the throughput run waits for the cat of the text to end.
throughput_limit=300
# 100 MB of 1,024 KB of 1,024 bytes, in lines of 100 bytes.
text_lines=1048576
drag_test=window::tests::bench::dragging_an_edge_across_eight_terminals_records_a_frame_for_each_cell_that_it_moves

echo "bench: building the release binary"
cargo build --release --locked --quiet || exit 1
ruta=$PWD/target/release/ruta
root=$(mktemp -d /tmp/ruta-bench.XXXXXX) || exit 1
# The process ids of the bench's Ruta, its shell host and their shells, for the cleanup.
started=''

# Ends each process in $started that still runs: SIGTERM first, so the shell host writes its
# files into the temporary folder and its shells get their hangup, then SIGKILL.
end_started() {
    [ -z "$started" ] && return
    kill $started 2>/dev/null
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        alive=''
        for pid in $started; do
            kill -0 "$pid" 2>/dev/null && alive="$alive $pid"
        done
        [ -z "$alive" ] && break
        sleep 0.5
    done
    [ -n "$alive" ] && kill -KILL $alive 2>/dev/null
    started=''
}

# Ends the processes whose command line names the temporary folder, such as a script of the
# throughput run that outlived its hangup. Only the bench's processes name it.
end_left_over() {
    processes=$(ps -axo pid=,command=)
    left_over=$(printf '%s\n' "$processes" | awk -v root="$root" 'index($0, root) { print $1 }')
    [ -n "$left_over" ] && kill -KILL $left_over 2>/dev/null
}

cleanup() {
    end_started
    end_left_over
    rm -rf "$root"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

# The median of the numbers on standard input.
median() {
    sort -n | awk '{ v[NR] = $1 } END { if (NR % 2) print v[(NR + 1) / 2]; else print (v[NR / 2] + v[NR / 2 + 1]) / 2 }'
}

# Waits up to $3 seconds for a line that starts with $2 in the file $1, and prints the rest of
# the first such line.
wait_for_line() {
    waited=0
    while [ "$waited" -lt "$(($3 * 20))" ]; do
        line=$(grep -m 1 "^$2 " "$1" 2>/dev/null) && {
            echo "${line#"$2 "}"
            return 0
        }
        sleep 0.05
        waited=$((waited + 1))
    done
    echo "bench: no line \"$2\" in $1 after $3 s" >&2
    return 1
}

# Makes the HOME $1 with a config file whose shell is the TOML array $2 and that ends in the
# lines $4, if given, and saved windows of one window at a fixed place with $3 terminals, 1 or
# 8, and no sidebar. A launch then restores the window without the welcome. Eight terminals
# are two columns of four, as in the test that drags an edge. The JSON must match the type Saved in src/saved.rs, which reads
# windows.json.
make_home() {
    state="$1/Library/Application Support/ruta"
    mkdir -p "$1/.config/ruta" "$state" || return 1
    # zsh asks a new user to set it up when HOME has no .zshrc.
    : >"$1/.zshrc"
    printf 'shell = %s\ncheck-for-updates = false\n' "$2" >"$1/.config/ruta/config.toml"
    [ -n "${4:-}" ] && printf '%b\n' "$4" >>"$1/.config/ruta/config.toml"
    if [ "$3" = 8 ]; then
        rects=''
        for x in 0 12; do
            for y in 0 3 6 9; do
                rects="$rects $x,$y,12,3"
            done
        done
    else
        rects='0,0,24,12'
    fi
    terminals=''
    for rect in $rects; do
        IFS=, read -r x y width height <<EOF
$rect
EOF
        terminals="$terminals{\"rect\":{\"x\":$x,\"y\":$y,\"width\":$width,\"height\":$height},\"folder\":\"$1\",\"name\":null},"
    done
    cat >"$state/windows.json" <<EOF
{"windows":[{"bounds":{"x":100,"y":100,"width":1200,"height":800},"grid":{"columns":24,"rows":12},"terminals":[${terminals%,}],"minimized":[],"focused":0,"sidebar":{"shown":false,"view":"file-tree"}}],"welcome_seen":true}
EOF
}

# Launches the bench's Ruta in the HOME $1, which make_home made, and waits for its first
# frame and its shell host. Sets app, host and frame_ms: the time from the launch to the end
# of the first frame. Perl takes the time and then becomes Ruta, so the time includes the
# start of the process.
launch() {
    (
        cd "$1" &&
            exec env -u CLAUDE_CONFIG_DIR HOME="$1" XDG_CONFIG_HOME="$1/.config" \
                XDG_STATE_HOME="$1/.local/state" CFFIXED_USER_HOME="$1" RUTA_BENCH="$1/frames" \
                perl -MTime::HiRes=time -e 'open my $f, ">", shift or die; printf $f "%.6f\n", time; close $f; exec @ARGV or die' \
                "$1/launched" "$ruta"
    ) >"$1/output" 2>&1 &
    app=$!
    started="$app"
    first=$(wait_for_line "$1/frames" first-frame 30) || return 1
    frame_ms=$(awk -v first="$first" -v launched="$(cat "$1/launched")" 'BEGIN { printf "%.0f", (first - launched) * 1000 }')
    host=''
    for _ in 1 2 3 4 5 6 7 8 9 10; do
        host=$(ps -axo pid=,ppid=,command= | awk -v app="$app" '$2 == app && / --shell-host / { print $1 }')
        [ -n "$host" ] && break
        sleep 0.5
    done
    if [ -z "$host" ]; then
        echo "bench: the shell host of process $app didn't start" >&2
        return 1
    fi
    started="$app $host"
}

# Waits for the file shell-started that shell.sh writes in the HOME $1, and sets shell_ms: the
# time from the launch to the start of the first shell.
wait_for_shell() {
    for _ in $(seq 200); do
        [ -f "$1/shell-started" ] && break
        sleep 0.05
    done
    if [ ! -f "$1/shell-started" ]; then
        echo "bench: the shell in $1 didn't start within 10 s" >&2
        return 1
    fi
    shell_ms=$(awk -v launched="$(cat "$1/launched")" '{ printf "%.0f", ($1 - launched) * 1000 }' "$1/shell-started")
}

# Records the shells of the shell host, so the cleanup ends them if the hangup doesn't.
note_shells() {
    started="$started $(ps -axo pid=,ppid= | awk -v host="$host" '$2 == host { print $1 }' | tr '\n' ' ')"
}

# The resident memory of the bench's Ruta and its shell host together, in KB.
resident_kb() {
    ps -o rss= -p "$app" -p "$host" | awk '{ kb += $1 } END { print kb }'
}

# The CPU time of the bench's Ruta and its shell host together, in seconds.
cpu_seconds() {
    ps -o time= -p "$app" -p "$host" | awk '{
        n = split($1, part, ":")
        seconds = 0
        for (i = 1; i <= n; i++) seconds = seconds * 60 + part[i]
        total += seconds
    } END { printf "%.2f\n", total }'
}

# Launches the bench's Ruta with 8 terminals at a zsh prompt in the HOME $1, with the config
# lines $2, if given, and appends number 4 to the file $3: the CPU of the app and the shell host
# over $idle_seconds, as a percent of one core, after the settling time. Sets resident: their
# memory in KB after the settling time.
idle_cpu() {
    make_home "$1" "$zsh" 8 "$2" && launch "$1" || return 1
    sleep "$settle"
    note_shells
    resident=$(resident_kb)
    before=$(cpu_seconds)
    sleep "$idle_seconds"
    after=$(cpu_seconds)
    awk -v before="$before" -v after="$after" -v seconds="$idle_seconds" \
        'BEGIN { printf "%.2f\n", (after - before) / seconds * 100 }' >>"$3"
    end_started
}

# The shell of the launches that measure number 1: it writes its start time to the file
# shell-started in HOME and becomes zsh. The competitors' table of docs/performance.md took its
# launch the same way, because Ghostty and Alacritty write no first frame.
cat >"$root/shell.sh" <<'EOF'
#!/bin/sh
perl -MTime::HiRes=time -e 'printf "%.6f\n", time' >"$HOME/shell-started.partial"
mv "$HOME/shell-started.partial" "$HOME/shell-started"
exec /bin/zsh
EOF

# The script that the throughput run's shell runs: it waits for the window to settle, times
# `cat` of the text, writes the seconds to the file `throughput` in HOME, and waits for its
# hangup.
cat >"$root/throughput.sh" <<'EOF'
#!/bin/sh
sleep 2
start=$(perl -MTime::HiRes=time -e 'printf "%.6f", time')
cat "$1"
end=$(perl -MTime::HiRes=time -e 'printf "%.6f", time')
echo "$start $end" | awk '{ printf "%.3f\n", $2 - $1 }' >"$HOME/throughput.partial"
mv "$HOME/throughput.partial" "$HOME/throughput"
exec sleep 3600
EOF
chmod +x "$root/throughput.sh"
perl -e 'for my $n (1 .. shift) { printf "%08d %s\n", $n, substr("The quick brown fox jumps over the lazy dog. " x 3, 0, 90) }' \
    "$text_lines" >"$root/text"

zsh='["/bin/zsh"]'
first_shell="[\"/bin/sh\", \"$root/shell.sh\"]"
throughput_shell="[\"/bin/sh\", \"$root/throughput.sh\", \"$root/text\"]"
: >"$root/launch" >"$root/first-frame" >"$root/memory" >"$root/idle" >"$root/blink" >"$root/throughput" >"$root/frame"

# The first launch after a build reads the program from disk, and no later launch does.
echo "bench: a launch that warms the disk cache"
make_home "$root/warm-up" "$first_shell" 1 && launch "$root/warm-up" && wait_for_shell "$root/warm-up" || exit 1
end_started

run=1
while [ "$run" -le "$runs" ]; do
    echo "bench: run $run of $runs"

    home=$root/$run-one
    make_home "$home" "$first_shell" 1 && launch "$home" && wait_for_shell "$home" || exit 1
    one_shell_ms=$shell_ms
    one_frame_ms=$frame_ms
    echo "$one_shell_ms" >>"$root/launch"
    echo "$one_frame_ms" >>"$root/first-frame"
    sleep "$settle"
    note_shells
    one_kb=$(resident_kb)
    end_started

    idle_cpu "$root/$run-eight" '' "$root/idle" || exit 1
    eight_kb=$resident
    awk -v eight="$eight_kb" -v one="$one_kb" 'BEGIN { printf "%.1f\n", (eight - one) / 7 / 1024 }' >>"$root/memory"
    # The cursor blinks only in the focused terminal, and only while the window draws frames,
    # so this line needs the screen unlocked and the window visible.
    idle_cpu "$root/$run-blink" '[cursor]\nblink = true' "$root/blink" || exit 1

    home=$root/$run-throughput
    make_home "$home" "$throughput_shell" 1 && launch "$home" || exit 1
    seconds=''
    for _ in $(seq $((throughput_limit * 2))); do
        [ -f "$home/throughput" ] && seconds=$(cat "$home/throughput") && break
        sleep 0.5
    done
    if [ -z "$seconds" ]; then
        echo "bench: the cat of the text didn't end within $throughput_limit s" >&2
        exit 1
    fi
    echo "$seconds" >>"$root/throughput"
    note_shells
    end_started

    # The window test drags the edge in GPUI's test platform with the headless renderer,
    # because the bench can't post mouse events to the app without the Accessibility
    # permission. Its first run builds the test binary.
    TMPDIR="$root" cargo test --release --locked --quiet --lib -- --exact "$drag_test" --nocapture |
        awk '$1 == "frame" { print $2 }' | median >>"$root/frame"

    echo "bench: run $run: launch $one_shell_ms ms to the first shell, $one_frame_ms ms to the first frame, throughput $seconds s," \
        "idle CPU $(tail -1 "$root/idle") %, blinking $(tail -1 "$root/blink") %, 1 terminal $one_kb KB, 8 terminals $eight_kb KB," \
        "frame time $(tail -1 "$root/frame") ms"

    run=$((run + 1))
done

echo
echo "1. Launch:              $(median <"$root/launch") ms to the first shell"
echo "   Launch:              $(median <"$root/first-frame") ms to the first frame"
echo "2. Latency:             measured by hand, see .scratch/checks-by-hand/issues/02-key-to-pixel-latency.md"
echo "3. Throughput:          $(median <"$root/throughput") s"
echo "4. Idle CPU:            $(median <"$root/idle") %"
echo "   Idle CPU, blinking:  $(median <"$root/blink") %, with cursor.blink = true"
echo "5. Memory per terminal: $(median <"$root/memory") MB"
echo "6. Frame time:          $(median <"$root/frame") ms"
