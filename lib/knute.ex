defmodule Knute do
  @moduledoc """
  Elixir TUI for managing Claude Code agents in git worktrees.
  """

  defdelegate start_agent(issue), to: Knute.AgentPool, as: :request_slot
  defdelegate stop_agent(issue_number), to: Knute.Agent, as: :stop
  defdelegate list_sessions(), to: Knute.AgentOutput, as: :list_sessions
  defdelegate create_pr(issue_number), to: Knute.GitHub.PullRequests, as: :create_for_issue
  defdelegate toggle_watchers(), to: Knute.Watcher.Supervisor, as: :toggle
end
