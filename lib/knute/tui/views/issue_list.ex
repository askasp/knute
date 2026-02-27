defmodule Knute.TUI.Views.IssueList do
  @moduledoc "Left pane (alt): GitHub issues."
  import Ratatouille.View

  def render(model) do
    panel(title: " ISSUES [2] ", height: :fill) do
      if model.issues == [] do
        label do
          text(content: "  No issues loaded", color: :white)
        end

        label do
          text(content: "  Press 'r' to refresh", color: :white)
        end
      else
        for {issue, idx} <- Enum.with_index(model.issues) do
          render_issue(issue, idx, model.cursor, model.view == :issues)
        end
      end
    end
  end

  defp render_issue(issue, idx, cursor, is_active_view) do
    selected = is_active_view and idx == cursor
    title = issue[:title] || ""
    title = if String.length(title) > 18, do: String.slice(title, 0, 18) <> "…", else: title

    label_tags =
      (issue[:labels] || [])
      |> Enum.take(2)
      |> Enum.join(",")

    if selected do
      label do
        text(content: "> ", color: :cyan, attributes: [:bold])
        text(content: "##{issue[:number]} ", color: :yellow, attributes: [:bold])
        text(content: title, color: :white, attributes: [:bold])
        if label_tags != "", do: text(content: " [#{label_tags}]", color: :magenta)
      end
    else
      label do
        text(content: "  ##{issue[:number]} ", color: :yellow)
        text(content: title, color: :white)
        if label_tags != "", do: text(content: " [#{label_tags}]", color: :magenta)
      end
    end
  end
end
