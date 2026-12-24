//! The agent's machine alone, as the worker of `own_agent/machine_krun.rs`: for `own_agent/machine_check.rs`, whose test
//! program cannot be the worker itself. In DuoWave the worker is the program itself (`--agent-machine <file>`).

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let flag = arguments.next();
    let file = arguments.next();
    match (flag, file) {
        (Some(flag), Some(file)) if flag == duowave_pc::own_agent::machine_krun::WORKER_FLAG => {
            std::process::exit(duowave_pc::own_agent::worker::run(std::path::Path::new(&file)))
        }
        _ => {
            eprintln!("usage: agent_machine_worker --agent-machine <file>");
            std::process::exit(2)
        }
    }
}
