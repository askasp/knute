defmodule Knute.Agent do
  @moduledoc "GenServer: one per Claude agent. Owns an Erlang Port for the claude process."
  use GenServer, restart: :temporary

  require Logger

  defstruct [:issue_number, :slug, :worktree_path, :repo_root, :port, :tmux_name, :exit_status]

  def start_link(opts) do
    issue_number = Keyword.fetch!(opts, :issue_number)
    GenServer.start_link(__MODULE__, opts, name: via(issue_number))
  end

  def start_for_issue(issue) do
    repo_root = get_repo_root()

    # Determine base branch (handle dependencies)
    base_branch = resolve_base_branch(repo_root, issue)

    # Create worktree
    case Knute.Worktree.create(repo_root, issue.number, issue.title, base_branch) do
      {:ok, wt} ->
        # Acquire lock
        case Knute.Lock.acquire(issue.number) do
          :ok ->
            slug = wt.slug

            # Create tmux session
            tmux_name = Knute.Tmux.session_name(issue.number, slug)
            Knute.Tmux.create_session(tmux_name, wt.path)

            DynamicSupervisor.start_child(Knute.AgentSupervisor, {
              __MODULE__,
              issue_number: issue.number,
              slug: slug,
              worktree_path: wt.path,
              repo_root: repo_root,
              tmux_name: tmux_name,
              prompt: issue.body || issue.title
            })

          {:error, {:locked, info}} ->
            Logger.warning("Issue ##{issue.number} is locked by #{inspect(info)}")
            {:error, :locked}

          {:error, reason} ->
            Logger.warning("Issue ##{issue.number} lock failed: #{inspect(reason)}")
            {:error, reason}
        end

      {:error, reason} ->
        Logger.error("Failed to create worktree for ##{issue.number}: #{reason}")
        {:error, reason}
    end
  end

  def stop(issue_number) do
    case Registry.lookup(Knute.Registry, {:agent, issue_number}) do
      [{pid, _}] -> GenServer.stop(pid, :normal)
      [] -> {:error, :not_found}
    end
  end

  def get_state(issue_number) do
    case Registry.lookup(Knute.Registry, {:agent, issue_number}) do
      [{pid, _}] -> GenServer.call(pid, :get_state)
      [] -> nil
    end
  end

  # GenServer callbacks

  @impl true
  def init(opts) do
    issue_number = Keyword.fetch!(opts, :issue_number)
    slug = Keyword.fetch!(opts, :slug)
    worktree_path = Keyword.fetch!(opts, :worktree_path)
    repo_root = Keyword.fetch!(opts, :repo_root)
    tmux_name = Keyword.fetch!(opts, :tmux_name)
    prompt = Keyword.fetch!(opts, :prompt)

    Registry.register(Knute.Registry, {:agent, issue_number}, nil)

    # Trap exits so terminate/2 is called on shutdown
    Process.flag(:trap_exit, true)

    Knute.AgentOutput.set_status(issue_number, :running)

    # Build the claude command
    claude_path = System.find_executable("claude") || "claude"

    {executable, args} =
      Knute.Sandbox.build_command(
        worktree_path,
        repo_root,
        claude_path,
        ["-p", prompt, "--dangerously-skip-permissions"]
      )

    # Open port
    port =
      Port.open({:spawn_executable, executable}, [
        :binary,
        :exit_status,
        {:args, args},
        {:cd, worktree_path},
        :stderr_to_stdout,
        {:line, 4096}
      ])

    state = %__MODULE__{
      issue_number: issue_number,
      slug: slug,
      worktree_path: worktree_path,
      repo_root: repo_root,
      port: port,
      tmux_name: tmux_name
    }

    {:ok, state}
  end

  @impl true
  def handle_call(:get_state, _from, state) do
    {:reply, state, state}
  end

  @impl true
  def handle_info({port, {:data, {:eol, line}}}, %{port: port} = state) do
    Knute.AgentOutput.append(state.issue_number, line)
    {:noreply, state}
  end

  def handle_info({port, {:data, {:noeol, line}}}, %{port: port} = state) do
    Knute.AgentOutput.append(state.issue_number, line)
    {:noreply, state}
  end

  def handle_info({port, {:exit_status, status}}, %{port: port} = state) do
    state = %{state | exit_status: status, port: nil}

    if status == 0 do
      Knute.AgentOutput.set_status(state.issue_number, :done)
      Logger.info("Agent for ##{state.issue_number} completed successfully")
    else
      Knute.AgentOutput.set_status(state.issue_number, :error)
      Logger.warning("Agent for ##{state.issue_number} exited with status #{status}")
    end

    Knute.AgentPool.release_slot(state.issue_number)

    {:stop, :normal, state}
  end

  def handle_info({:EXIT, _pid, _reason}, state) do
    # Linked process died, clean up
    {:stop, :normal, state}
  end

  @impl true
  def terminate(_reason, state) do
    if state.port do
      # Send SIGTERM to the port's OS process
      try do
        Port.close(state.port)
      rescue
        _ -> :ok
      end
    end

    :ok
  end

  # Private helpers

  defp via(issue_number) do
    {:via, Registry, {Knute.Registry, {:agent, issue_number}}}
  end

  defp get_repo_root do
    case Application.get_env(:knute, :repo_path) do
      nil ->
        {:ok, root} = Knute.Git.repo_root()
        root

      path ->
        path
    end
  end

  defp resolve_base_branch(repo_root, issue) do
    deps = Map.get(issue, :depends_on, [])

    case deps do
      [dep | _] ->
        case Knute.Worktree.list(repo_root) do
          {:ok, worktrees} ->
            case Enum.find(worktrees, fn wt -> Map.get(wt, :issue_number) == dep end) do
              nil -> nil
              wt -> wt[:branch]
            end

          _ ->
            nil
        end

      _ ->
        nil
    end
  end
end
