#include <gtk/gtk.h>
#include <gdk/gdkx.h>
#include <stdint.h>

static GdkDisplay *desktop(void) {
    static gsize initialized;
    static GdkDisplay *display;
    if (!initialized) {
        initialized = 1;
        gdk_set_allowed_backends("x11");
        if (gtk_init_check(NULL, NULL)) {
            display = gdk_display_get_default();
            gdk_x11_display_set_window_scale(display, 1);
        }
    }
    return display;
}

void snazz_cursor(int32_t *x, int32_t *y) {
    GdkDisplay *display = desktop();
    if (display) {
        GdkSeat *seat = gdk_display_get_default_seat(display);
        gdk_device_get_position(gdk_seat_get_pointer(seat), NULL, x, y);
    }
}

void snazz_work_area(int32_t x, int32_t y, int32_t *rect) {
    GdkDisplay *display = desktop();
    if (!display) return;
    GdkMonitor *monitor = gdk_display_get_monitor_at_point(display, x, y);
    if (!monitor) return;
    GdkRectangle area;
    gdk_monitor_get_workarea(monitor, &area);
    rect[0] = area.x;
    rect[1] = area.y;
    rect[2] = area.width;
    rect[3] = area.height;
}

char *snazz_clipboard(void) {
    GdkDisplay *display = desktop();
    if (!display) return NULL;
    return gtk_clipboard_wait_for_text(gtk_clipboard_get_for_display(display, GDK_SELECTION_CLIPBOARD));
}

void snazz_clipboard_free(char *text) {
    g_free(text);
}

void *snazz_menu_new(void) {
    return desktop() ? g_object_ref_sink(gtk_menu_new()) : NULL;
}

void snazz_menu_free(void *menu) {
    g_object_unref(menu);
}

void snazz_menu_append(void *menu, const char *label, uint32_t id, int32_t check, void *sub) {
    GtkWidget *item;
    if (!label) {
        item = gtk_separator_menu_item_new();
    } else if (check < 0) {
        item = gtk_menu_item_new_with_label(label);
    } else {
        item = gtk_check_menu_item_new_with_label(label);
        gtk_check_menu_item_set_active(GTK_CHECK_MENU_ITEM(item), check);
    }

    if (sub) gtk_menu_item_set_submenu(GTK_MENU_ITEM(item), sub);
    if (id) g_object_set_data(G_OBJECT(item), "snazzamp-id", GUINT_TO_POINTER(id));
    gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
}

static void select_item(GtkMenuItem *item, gpointer data) {
    uint32_t *selected = data;
    *selected = GPOINTER_TO_UINT(g_object_get_data(G_OBJECT(item), "snazzamp-id"));
}

static void connect_items(GtkWidget *menu, uint32_t *selected) {
    GList *items = gtk_container_get_children(GTK_CONTAINER(menu));
    for (GList *node = items; node; node = node->next) {
        GtkMenuItem *item = GTK_MENU_ITEM(node->data);
        GtkWidget *sub = gtk_menu_item_get_submenu(item);
        if (sub) connect_items(sub, selected);
        else if (g_object_get_data(G_OBJECT(item), "snazzamp-id")) {
            g_signal_connect(item, "activate", G_CALLBACK(select_item), selected);
        }
    }
    g_list_free(items);
}

static void finish_menu(GtkMenuShell *menu, gpointer data) {
    (void)menu;
    g_main_loop_quit(data);
}

uint32_t snazz_menu_show(void *menu) {
    uint32_t selected = 0;
    GMainLoop *loop = g_main_loop_new(NULL, FALSE);
    connect_items(menu, &selected);
    g_signal_connect(menu, "selection-done", G_CALLBACK(finish_menu), loop);
    g_signal_connect(menu, "deactivate", G_CALLBACK(finish_menu), loop);
    gtk_widget_show_all(GTK_WIDGET(menu));

    GdkDisplay *display = desktop();
    GdkWindow *root = gdk_get_default_root_window();
    GdkDevice *pointer = gdk_seat_get_pointer(gdk_display_get_default_seat(display));
    GdkEvent *event = gdk_event_new(GDK_BUTTON_RELEASE);
    event->button.window = g_object_ref(root);
    event->button.button = 3;
    // CurrentTime lets X11 timestamp the grab without waiting on a root-window event.
    event->button.time = GDK_CURRENT_TIME;
    gdk_event_set_device(event, pointer);
    gdk_event_set_source_device(event, pointer);
    GdkRectangle anchor = {0, 0, 1, 1};
    snazz_cursor(&anchor.x, &anchor.y);
    gtk_menu_popup_at_rect(GTK_MENU(menu), root, &anchor, GDK_GRAVITY_SOUTH_EAST, GDK_GRAVITY_NORTH_WEST, event);
    gdk_event_free(event);
    if (gtk_widget_get_mapped(GTK_WIDGET(menu))) g_main_loop_run(loop);
    g_signal_handlers_disconnect_by_data(menu, loop);
    g_main_loop_unref(loop);
    return selected;
}
