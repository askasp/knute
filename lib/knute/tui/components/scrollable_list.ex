defmodule Knute.TUI.Components.ScrollableList do
  @moduledoc "Reusable list with cursor + scroll."
  import Ratatouille.View

  def render(items, cursor, viewport_height, opts \\ []) do
    render_fn = Keyword.get(opts, :render_fn, &default_render/2)
    offset = scroll_offset(cursor, viewport_height, length(items))

    visible =
      items
      |> Enum.with_index()
      |> Enum.slice(offset, max(viewport_height, 1))

    for {item, idx} <- visible do
      is_selected = idx == cursor

      if is_selected do
        label do
          text(content: "> ", color: :cyan, attributes: [:bold])
          render_fn.(item, true)
        end
      else
        label do
          text(content: "  ")
          render_fn.(item, false)
        end
      end
    end
  end

  defp default_render(item, _selected) do
    text(content: to_string(item))
  end

  defp scroll_offset(_cursor, viewport_height, _total) when viewport_height <= 0, do: 0

  defp scroll_offset(cursor, viewport_height, total) do
    # Keep cursor visible with some padding
    padding = min(3, div(viewport_height, 4))
    max_offset = max(total - viewport_height, 0)

    cond do
      cursor < padding -> 0
      cursor > total - padding -> max_offset
      true -> min(max(cursor - padding, 0), max_offset)
    end
  end
end
