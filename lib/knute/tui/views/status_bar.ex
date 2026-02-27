defmodule Knute.TUI.Views.StatusBar do
  @moduledoc "Bottom bar: mode, repo, watcher status, flash."
  import Ratatouille.View

  def render(model) do
    repo = model.repo_name || "no repo"

    active =
      model.sessions
      |> Enum.count(fn s -> s[:status] == :running end)

    total = length(model.sessions)
    agent_text = "#{active}/#{total} agents"

    mode_text =
      case model.mode do
        :normal -> "[N]"
        :command -> "[:]"
        :help -> "[?]"
      end

    watcher_color = if model.watchers_enabled, do: :green, else: :white
    watcher_text = if model.watchers_enabled, do: "watcher: ON", else: "watcher: OFF"

    {flash_text, flash_color} =
      case model.flash do
        {msg, :error} -> {" | #{msg}", :red}
        {msg, :info} -> {" | #{msg}", :green}
        _ -> {"", :white}
      end

    bar do
      label do
        text(content: " knute ", color: :black, background: :cyan, attributes: [:bold])
        text(content: " ")
        text(content: repo, color: :white)
        text(content: " | ")
        text(content: watcher_text, color: watcher_color)
        text(content: " | ")
        text(content: agent_text, color: :yellow)
        text(content: flash_text, color: flash_color)
        text(content: "  #{mode_text} ?=help", color: :cyan)
      end
    end
  end
end
