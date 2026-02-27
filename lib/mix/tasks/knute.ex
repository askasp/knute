defmodule Mix.Tasks.Knute do
  @moduledoc "Launch the Knute TUI."
  @shortdoc "Launch Knute TUI"
  use Mix.Task

  @impl true
  def run(args) do
    Mix.Task.run("app.start")
    Knute.CLI.run(args)
  end
end
