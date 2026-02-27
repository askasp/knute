defmodule Knute.TUI.Views.SessionList do
  @moduledoc "Left pane: agents/worktrees with status indicators."
  import Ratatouille.View
  alias Knute.TUI.Components.Spinner

  def render(model) do
    panel(title: " SESSIONS [1] ", height: :fill) do
      if model.sessions == [] do
        label do
          text(content: "  No active sessions", color: :white)
        end
      else
        for {session, idx} <- Enum.with_index(model.sessions) do
          render_session(session, idx, model.cursor, model.tick, model.view == :sessions)
        end
      end
    end
  end

  defp render_session(session, idx, cursor, tick, is_active_view) do
    {icon, icon_color} = Spinner.status_icon(session[:status] || :running, tick)
    selected = is_active_view and idx == cursor
    issue = session[:issue_number]
    name = session[:slug] || session[:branch] || "unknown"
    name = if String.length(name) > 18, do: String.slice(name, 0, 18) <> "…", else: name

    if selected do
      label do
        text(content: "> ", color: :cyan, attributes: [:bold])
        text(content: "#{icon} ", color: icon_color)
        text(content: "##{issue} ", color: :cyan, attributes: [:bold])
        text(content: name, color: :white, attributes: [:bold])
      end
    else
      label do
        text(content: "  #{icon} ", color: icon_color)
        text(content: "##{issue} ", color: :cyan)
        text(content: name, color: :white)
      end
    end
  end
end
