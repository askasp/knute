defmodule Knute.Application do
  @moduledoc false
  use Application

  @impl true
  def start(_type, _args) do
    children = [
      {Registry, keys: :unique, name: Knute.Registry},
      Knute.AgentOutput,
      Knute.AgentPool,
      {DynamicSupervisor, name: Knute.AgentSupervisor, strategy: :one_for_one},
      {DynamicSupervisor, name: Knute.OptionalSupervisor, strategy: :one_for_one}
    ]

    opts = [strategy: :rest_for_one, name: Knute.Supervisor]
    {:ok, sup} = Supervisor.start_link(children, opts)

    # Start the TUI loop in a linked task (only when running as release/burrito)
    if Application.get_env(:knute, :start_tui, false) do
      Task.start_link(fn -> Knute.CLI.run() end)
    end

    {:ok, sup}
  end
end
