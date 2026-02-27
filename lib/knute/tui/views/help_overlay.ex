defmodule Knute.TUI.Views.HelpOverlay do
  @moduledoc "Help overlay showing all keybindings."
  import Ratatouille.View

  @keybindings [
    {"j / k", "Move cursor down / up"},
    {"J / K", "Scroll preview down / up"},
    {"g / G", "Jump to top / bottom of list"},
    {"Enter / o", "Attach to session (tmux)"},
    {"s", "Start agent on selected issue"},
    {"Tab", "Cycle preview: Output → Diff → Issue"},
    {"1 / 2", "Switch view: Sessions / Issues"},
    {"n", "New worktree (enters command mode)"},
    {"d", "Kill selected worktree"},
    {"p", "Create PR for selected session"},
    {"w", "Toggle watcher on/off"},
    {"r", "Refresh issues + sessions"},
    {":", "Enter command mode"},
    {"?", "Toggle this help"},
    {"q", "Quit"}
  ]

  @commands [
    {":new <branch>", "Create new worktree"},
    {":kill", "Kill selected worktree"},
    {":pr", "Create PR for selected session"},
    {":set max_parallel N", "Set max parallel agents"}
  ]

  def render(_model) do
    overlay(padding: 4) do
      panel(title: " Help — press ? or Esc to close ", color: :cyan) do
        label do
          text(content: " Keybindings", color: :cyan, attributes: [:bold])
        end

        label(content: "")

        for {key, desc} <- @keybindings do
          label do
            text(content: "  #{String.pad_trailing(key, 14)}", color: :yellow)
            text(content: desc, color: :white)
          end
        end

        label(content: "")

        label do
          text(content: " Commands", color: :cyan, attributes: [:bold])
        end

        label(content: "")

        for {cmd, desc} <- @commands do
          label do
            text(content: "  #{String.pad_trailing(cmd, 24)}", color: :yellow)
            text(content: desc, color: :white)
          end
        end
      end
    end
  end
end
