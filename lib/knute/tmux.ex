defmodule Knute.Tmux do
  @moduledoc "Tmux session management for interactive agent access."

  @prefix "knute"

  def session_name(issue_number, slug) do
    "#{@prefix}-#{issue_number}-#{slug}"
  end

  def create_session(name, worktree_path) do
    case System.cmd("tmux", ["new-session", "-d", "-s", name, "-c", worktree_path], stderr_to_stdout: true) do
      {_, 0} -> :ok
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def kill_session(name) do
    System.cmd("tmux", ["kill-session", "-t", name], stderr_to_stdout: true)
    :ok
  end

  def session_exists?(name) do
    case System.cmd("tmux", ["has-session", "-t", name], stderr_to_stdout: true) do
      {_, 0} -> true
      _ -> false
    end
  end

  def attach(session_name) do
    # This replaces the current process's terminal with tmux
    # When the user detaches, control returns here
    port =
      Port.open({:spawn_executable, System.find_executable("tmux")}, [
        :binary,
        :exit_status,
        :nouse_stdio,
        args: ["attach-session", "-t", session_name]
      ])

    receive do
      {^port, {:exit_status, _}} -> :ok
    end
  end

  def send_keys(session_name, keys) do
    System.cmd("tmux", ["send-keys", "-t", session_name, keys, "Enter"], stderr_to_stdout: true)
    :ok
  end

  def capture_pane(session_name, lines \\ 100) do
    case System.cmd("tmux", ["capture-pane", "-t", session_name, "-p", "-S", "-#{lines}"],
           stderr_to_stdout: true
         ) do
      {output, 0} -> {:ok, output}
      {err, _} -> {:error, String.trim(err)}
    end
  end

  def list_sessions do
    case System.cmd("tmux", ["list-sessions", "-F", "#{@prefix}-#{"{#S}"}"], stderr_to_stdout: true) do
      {output, 0} ->
        sessions =
          output
          |> String.split("\n", trim: true)
          |> Enum.filter(&String.starts_with?(&1, @prefix))

        {:ok, sessions}

      _ ->
        {:ok, []}
    end
  end
end
