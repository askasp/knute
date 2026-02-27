defmodule Knute.TUI.Components.TextViewer do
  @moduledoc "Scrollable text display."
  import Ratatouille.View

  def render(lines, scroll_offset, _viewport_height) when is_list(lines) do
    viewport(offset_y: scroll_offset) do
      for line <- lines do
        label(content: line)
      end
    end
  end

  def render(text, scroll_offset, viewport_height) when is_binary(text) do
    lines = String.split(text, "\n")
    render(lines, scroll_offset, viewport_height)
  end
end
