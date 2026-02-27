defmodule Knute.TUI.Views.Preview do
  @moduledoc "Right pane: agent output / diff / issue body."
  import Ratatouille.View

  def render(model) do
    tab_bar = render_tab_bar(model.preview_tab)
    content = render_content(model)

    panel(title: " Preview ", height: :fill) do
      tab_bar
      content
    end
  end

  defp render_tab_bar(active_tab) do
    label do
      render_tab("Output", :output, active_tab)
      text(content: "  ")
      render_tab("Diff", :diff, active_tab)
      text(content: "  ")
      render_tab("Issue", :issue, active_tab)
    end
  end

  defp render_tab(name, tab, active_tab) do
    if tab == active_tab do
      text(content: "[#{name}]", color: :cyan, attributes: [:bold])
    else
      text(content: " #{name} ", color: :white)
    end
  end

  defp render_content(model) do
    case model.preview_tab do
      :output -> render_output(model)
      :diff -> render_diff(model)
      :issue -> render_issue_body(model)
    end
  end

  defp render_output(model) do
    case get_selected_session(model) do
      nil ->
        label(content: "")
        label do
          text(content: "  Select a session to view output", color: :white)
        end

      session ->
        lines = Knute.AgentOutput.get_output(session[:issue_number], 200)

        viewport(offset_y: model.preview_scroll) do
          if lines == [] do
            label do
              text(content: "  Waiting for output...", color: :white)
            end
          else
            for line <- lines do
              label(content: line)
            end
          end
        end
    end
  end

  defp render_diff(model) do
    case get_selected_session(model) do
      nil ->
        label do
          text(content: "  Select a session to view diff", color: :white)
        end

      session ->
        repo_root = model.repo_root || "."

        case Knute.Git.diff(session[:path] || repo_root, "HEAD~1") do
          {:ok, diff} when diff != "" ->
            viewport(offset_y: model.preview_scroll) do
              for line <- String.split(diff, "\n") do
                render_diff_line(line)
              end
            end

          _ ->
            label do
              text(content: "  No changes yet", color: :white)
            end
        end
    end
  end

  defp render_diff_line(line) do
    cond do
      String.starts_with?(line, "+") ->
        label do
          text(content: line, color: :green)
        end

      String.starts_with?(line, "-") ->
        label do
          text(content: line, color: :red)
        end

      String.starts_with?(line, "@@") ->
        label do
          text(content: line, color: :cyan)
        end

      true ->
        label(content: line)
    end
  end

  defp render_issue_body(model) do
    item = Knute.TUI.Model.selected_item(model)

    body =
      cond do
        item == nil -> "Select an item to view details"
        model.view == :issues -> item[:body] || "No description"
        true -> item[:title] || item[:slug] || "No description"
      end

    viewport(offset_y: model.preview_scroll) do
      for line <- String.split(body, "\n") do
        label(content: line)
      end
    end
  end

  defp get_selected_session(model) do
    if model.view == :sessions do
      Enum.at(model.sessions, model.cursor)
    else
      nil
    end
  end
end
