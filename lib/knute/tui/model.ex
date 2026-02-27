defmodule Knute.TUI.Model do
  @moduledoc "All TUI state."

  defstruct [
    :repo_root,
    :repo_name,
    :window,
    mode: :normal,
    view: :sessions,
    sessions: [],
    issues: [],
    cursor: 0,
    scroll_offset: 0,
    preview_tab: :output,
    preview_scroll: 0,
    command_buffer: "",
    flash: nil,
    flash_timer: 0,
    watchers_enabled: false,
    tick: 0
  ]

  def current_list(%{view: :sessions} = model), do: model.sessions
  def current_list(%{view: :issues} = model), do: model.issues

  def selected_item(model) do
    list = current_list(model)
    Enum.at(list, model.cursor)
  end

  def clamp_cursor(model) do
    list = current_list(model)
    max = max(length(list) - 1, 0)
    %{model | cursor: min(max(model.cursor, 0), max)}
  end

  def set_flash(model, message, level \\ :info) do
    %{model | flash: {message, level}, flash_timer: 10}
  end

  def tick_flash(model) do
    case model.flash_timer do
      n when n > 0 -> %{model | flash_timer: n - 1}
      _ -> %{model | flash: nil}
    end
  end
end
