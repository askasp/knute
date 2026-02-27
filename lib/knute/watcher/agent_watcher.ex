defmodule Knute.Watcher.AgentWatcher do
  @moduledoc "Auto-create PRs when agents finish successfully."
  use GenServer

  require Logger

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: __MODULE__)
  end

  @impl true
  def init(_opts) do
    schedule_check()
    {:ok, %{pr_created: MapSet.new()}}
  end

  @impl true
  def handle_info(:check, state) do
    state = check_completed_agents(state)
    schedule_check()
    {:noreply, state}
  end

  defp check_completed_agents(state) do
    sessions = Knute.AgentOutput.list_sessions()

    Enum.reduce(sessions, state, fn session, acc ->
      issue_number = session.issue_number

      if session.status == :done and issue_number not in acc.pr_created do
        Logger.info("Agent for ##{issue_number} is done, creating PR")

        case Knute.GitHub.PullRequests.create_for_issue(issue_number) do
          {:ok, url} ->
            Logger.info("PR created for ##{issue_number}: #{url}")
            %{acc | pr_created: MapSet.put(acc.pr_created, issue_number)}

          {:error, reason} ->
            Logger.warning("Failed to create PR for ##{issue_number}: #{inspect(reason)}")
            acc
        end
      else
        acc
      end
    end)
  end

  defp schedule_check do
    Process.send_after(self(), :check, Knute.Config.agent_check_interval())
  end
end
