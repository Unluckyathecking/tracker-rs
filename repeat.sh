set -eu
again() {
  n=0
  while [ $n -lt $1 ]; do
    out=$(cargo test --locked $2 2>&1) || { echo "$out"; echo "stopped after $n repeats"; exit 1; }
    for name in $3; do echo "$out" | grep -q "test $name ... ok"; done
    n=$((n + 1))
  done
  echo "REPEATS $n of $2"
}
again 20 "-p tracker-app --test recovery" "points_put_by_hand_survive_a_killed_program tracking_survives_a_program_killed_in_the_middle_of_it"
again 40 "-p tracker-core --test project_recovery --test project_recovery_crash" "many_windows_can_start_and_stop_at_once a_program_that_is_killed_leaves_its_work_to_the_next_one"
