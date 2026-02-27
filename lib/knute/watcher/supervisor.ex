defmodule Knute.Watcher.Supervisor do
  @moduledoc "Supervisor for all watcher GenServers. Can be toggled on/off."
  use Supervisor

  def start_link(opts) do
    Supervisor.start_link(__MODULE__, opts, name: __MODULE__)
  end

  def toggle do
    case Process.whereis(__MODULE__) do
      nil ->
        DynamicSupervisor.start_child(Knute.OptionalSupervisor, {__MODULE__, []})
        :enabled

      _pid ->
        DynamicSupervisor.terminate_child(Knute.OptionalSupervisor, Process.whereis(__MODULE__))
        :disabled
    end
  end

  def enabled? do
    Process.whereis(__MODULE__) != nil
  end

  @impl true
  def init(_opts) do
    children = [
      Knute.GitHub.Issues,
      Knute.Watcher.IssueWatcher,
      Knute.Watcher.CommentWatcher,
      Knute.Watcher.MergeWatcher,
      Knute.Watcher.AgentWatcher
    ]

    Supervisor.init(children, strategy: :one_for_one)
  end
end
