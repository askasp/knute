defmodule Knute.Watcher.IssueWatcher do
  @moduledoc "Auto-start agents for issues labeled with the knute label."
  use GenServer

  require Logger

  def start_link(opts \\ []) do
    GenServer.start_link(__MODULE__, opts, name: __MODULE__)
  end

  @impl true
  def init(_opts) do
    schedule_poll()
    {:ok, %{started_issues: MapSet.new()}}
  end

  @impl true
  def handle_info(:poll, state) do
    state = poll_issues(state)
    schedule_poll()
    {:noreply, state}
  end

  defp poll_issues(state) do
    label = Knute.Config.agent_label()

    case Knute.GitHub.Issues.fetch_issues(label) do
      {:ok, issues} ->
        Enum.reduce(issues, state, fn issue, acc ->
          if issue.number in acc.started_issues do
            acc
          else
            # Check dependencies are satisfied
            if dependencies_met?(issue) and not Knute.Lock.locked?(issue.number) do
              Logger.info("Auto-starting agent for issue ##{issue.number}: #{issue.title}")

              case Knute.AgentPool.request_slot(issue) do
                :granted ->
                  Knute.Agent.start_for_issue(issue)
                  %{acc | started_issues: MapSet.put(acc.started_issues, issue.number)}

                {:queued, pos} ->
                  Logger.info("Issue ##{issue.number} queued at position #{pos}")
                  Knute.AgentOutput.set_status(issue.number, :queued)
                  %{acc | started_issues: MapSet.put(acc.started_issues, issue.number)}
              end
            else
              acc
            end
          end
        end)

      {:error, reason} ->
        Logger.warning("Failed to fetch issues: #{inspect(reason)}")
        state
    end
  end

  defp dependencies_met?(issue) do
    case issue.depends_on do
      [] ->
        true

      deps ->
        Enum.all?(deps, fn dep_number ->
          Knute.AgentOutput.get_status(dep_number) == :done
        end)
    end
  end

  defp schedule_poll do
    Process.send_after(self(), :poll, Knute.Config.issue_poll_interval())
  end
end
