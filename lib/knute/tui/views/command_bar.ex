defmodule Knute.TUI.Views.CommandBar do
  @moduledoc "Command input line (: mode)."
  import Ratatouille.View

  def render(model) do
    if model.mode == :command do
      bar do
        label do
          text(content: ":", color: :yellow, attributes: [:bold])
          text(content: model.command_buffer, color: :white)
          text(content: "█", color: :white)
        end
      end
    else
      Knute.TUI.Views.StatusBar.render(model)
    end
  end
end
