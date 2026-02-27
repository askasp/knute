defmodule Knute.Watcher.MergeWatcher do
  @moduledoc "Cleanup worktrees when PRs are merged."
  use GenServer

  require Logger

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: __MODULE__)
  end

  @impl true
  def init(_opts) do
    schedule_poll()
    {:ok, %{cleaned_branches: MapSet.new()}}
  end

  @impl true
  def handle_info(:poll, state) do
    state = poll_merged(state)
    schedule_poll()
    {:noreply, state}
  end

  defp poll_merged(state) do
    case Knute.GitHub.PullRequests.list_merged() do
      {:ok, prs} ->
        repo_root = get_repo_root()

        Enum.reduce(prs, state, fn pr, acc ->
          branch = pr[:headRefName] || ""

          if branch in acc.cleaned_branches or not String.starts_with?(branch, "issue-") do
            acc
          else
            Logger.info("PR merged for branch #{branch}, cleaning up worktree")

            # Find and remove the worktree
            case Knute.Worktree.list(repo_root) do
              {:ok, worktrees} ->
                case Enum.find(worktrees, fn wt -> wt[:branch] == branch end) do
                  nil ->
                    acc

                  wt ->
                    # Release lock
                    if wt[:issue_number], do: Knute.Lock.release(wt[:issue_number])

                    # Kill tmux session if exists
                    tmux_name = Knute.Tmux.session_name(wt[:issue_number], wt[:slug] || "")
                    Knute.Tmux.kill_session(tmux_name)

                    # Remove worktree
                    Knute.Worktree.remove(repo_root, wt[:path])

                    # Clear output
                    if wt[:issue_number], do: Knute.AgentOutput.clear(wt[:issue_number])

                    %{acc | cleaned_branches: MapSet.put(acc.cleaned_branches, branch)}
                end

              _ ->
                acc
            end
          end
        end)

      _ ->
        state
    end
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

  defp schedule_poll do
    Process.send_after(self(), :poll, Knute.Config.merge_poll_interval())
  end
end
